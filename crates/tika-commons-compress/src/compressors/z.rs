// SPDX-License-Identifier: Apache-2.0

//! `org.apache.commons.compress.compressors.z.ZCompressorInputStream`
//! (Unix `compress`), over `LZWInputStream` and a little-endian
//! `BitInputStream`.

use std::io::{self, Read};

use super::MemoryLimitException;

const MAGIC_1: i64 = 0x1f;
const MAGIC_2: i64 = 0x9d;
const BLOCK_MODE_MASK: i64 = 0x80;
const MAX_CODE_SIZE_MASK: i64 = 0x1f;
const MAX_CODE_SIZE: i32 = 31;
const DEFAULT_CODE_SIZE: i32 = 9;
const UNUSED_PREFIX: i32 = -1;

/// `BitInputStream(in, LITTLE_ENDIAN)`, for code sizes up to 31 bits.
struct BitInputStream<R> {
    inner: R,
    bits_cached: u64,
    bits_cached_size: i32,
}

impl<R: Read> BitInputStream<R> {
    /// `readBits(count)`: -1 when the input ends first.
    fn read_bits(&mut self, count: i32) -> io::Result<i64> {
        while self.bits_cached_size < count && self.bits_cached_size < 57 {
            let mut b = [0u8; 1];
            if crate::utils::read_fully(&mut self.inner, &mut b)? == 0 {
                return Ok(-1);
            }
            self.bits_cached |= u64::from(b[0]) << self.bits_cached_size;
            self.bits_cached_size += 8;
        }
        let bits_out = self.bits_cached & ((1u64 << count) - 1);
        self.bits_cached >>= count;
        self.bits_cached_size -= count;
        Ok(bits_out as i64)
    }

    fn clear_bit_cache(&mut self) {
        self.bits_cached = 0;
        self.bits_cached_size = 0;
    }
}

/// `ZCompressorInputStream(in, memoryLimitInKiB)`.
pub struct ZCompressorInputStream<R> {
    input: BitInputStream<R>,
    block_mode: bool,
    max_code_size: i32,
    total_codes_read: i64,
    clear_code: i32,
    code_size: i32,
    previous_code_first_char: u8,
    previous_code: i32,
    table_size: i32,
    prefixes: Vec<i32>,
    characters: Vec<u8>,
    output_stack: Vec<u8>,
    output_stack_location: usize,
}

impl<R> std::fmt::Debug for ZCompressorInputStream<R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ZCompressorInputStream")
            .field("max_code_size", &self.max_code_size)
            .finish_non_exhaustive()
    }
}

impl<R: Read> ZCompressorInputStream<R> {
    /// Reads the 3-byte header and sizes the tables; a table over
    /// `memory_limit_in_kib` (-1: none) is a [`MemoryLimitException`].
    pub fn new(inner: R, memory_limit_in_kib: i32) -> io::Result<Self> {
        let mut input = BitInputStream {
            inner,
            bits_cached: 0,
            bits_cached_size: 0,
        };
        let first_byte = input.read_bits(8)?;
        let second_byte = input.read_bits(8)?;
        let third_byte = input.read_bits(8)?;
        if first_byte != MAGIC_1 || second_byte != MAGIC_2 || third_byte < 0 {
            return Err(io::Error::other("Input is not in .Z format"));
        }
        let block_mode = third_byte & BLOCK_MODE_MASK != 0;
        let max_code_size = (third_byte & MAX_CODE_SIZE_MASK) as i32;
        let mut s = ZCompressorInputStream {
            input,
            block_mode,
            max_code_size,
            total_codes_read: 0,
            clear_code: -1,
            code_size: DEFAULT_CODE_SIZE,
            previous_code_first_char: 0,
            previous_code: UNUSED_PREFIX,
            table_size: 0,
            prefixes: Vec::new(),
            characters: Vec::new(),
            output_stack: Vec::new(),
            output_stack_location: 0,
        };
        if block_mode {
            s.clear_code = 1 << (DEFAULT_CODE_SIZE - 1);
        }
        s.initialize_tables(max_code_size, memory_limit_in_kib)?;
        s.clear_entries();
        Ok(s)
    }

    /// `initializeTables(maxCodeSize, memoryLimitKiB)`. Java's
    /// `IllegalArgumentException`s are `InvalidInput` errors.
    fn initialize_tables(&mut self, max_code_size: i32, memory_limit_kib: i32) -> io::Result<()> {
        if max_code_size <= 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("maxCodeSize is {max_code_size}, must be bigger than 0"),
            ));
        }
        if memory_limit_kib > -1 {
            let max_table_size = 1i64 << max_code_size;
            // 4 (prefixes) + 1 (characters) + 1 (outputStack)
            let memory_usage_kib = (max_table_size * 6) >> 10;
            if memory_usage_kib > i64::from(memory_limit_kib) {
                return Err(MemoryLimitException::new(
                    memory_usage_kib,
                    i64::from(memory_limit_kib),
                )
                .into());
            }
        }
        if (1i64 << max_code_size) < 256 || self.code_size > max_code_size {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("maxCodeSize {max_code_size} is out of bounds."),
            ));
        }
        let max_table_size = 1usize << max_code_size;
        self.prefixes = vec![0; max_table_size];
        self.characters = vec![0; max_table_size];
        self.output_stack = vec![0; max_table_size];
        self.output_stack_location = max_table_size;
        for i in 0..256 {
            self.prefixes[i] = -1;
            self.characters[i] = i as u8;
        }
        Ok(())
    }

    fn clear_entries(&mut self) {
        self.table_size = (1 << 8) + i32::from(self.block_mode);
    }

    fn read_next_code(&mut self) -> io::Result<i32> {
        if self.code_size > MAX_CODE_SIZE {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Code size must not be bigger than 31",
            ));
        }
        let code = self.input.read_bits(self.code_size)? as i32;
        if code >= 0 {
            self.total_codes_read += 1;
        }
        Ok(code)
    }

    fn re_align_reading(&mut self) -> io::Result<()> {
        let mut code_reads_to_throw_away = 8 - self.total_codes_read % 8;
        if code_reads_to_throw_away == 8 {
            code_reads_to_throw_away = 0;
        }
        for _ in 0..code_reads_to_throw_away {
            self.read_next_code()?;
        }
        self.input.clear_bit_cache();
        Ok(())
    }

    fn add_entry_bounded(&mut self, previous_code: i32, character: u8, max_table_size: i32) -> i32 {
        if self.table_size < max_table_size {
            let t = self.table_size as usize;
            self.prefixes[t] = previous_code;
            self.characters[t] = character;
            self.table_size += 1;
            return t as i32;
        }
        -1
    }

    fn add_entry(&mut self, previous_code: i32, character: u8) -> io::Result<i32> {
        let max_table_size = 1 << self.code_size;
        let r = self.add_entry_bounded(previous_code, character, max_table_size);
        if self.table_size == max_table_size && self.code_size < self.max_code_size {
            self.re_align_reading()?;
            self.code_size += 1;
        }
        Ok(r)
    }

    fn add_repeat_of_previous_code(&mut self) -> io::Result<i32> {
        if self.previous_code == -1 {
            return Err(io::Error::other(
                "The first code can't be a reference to its preceding code",
            ));
        }
        self.add_entry(self.previous_code, self.previous_code_first_char)
    }

    fn expand_code_to_output_stack(
        &mut self,
        code: i32,
        added_unfinished_entry: bool,
    ) -> io::Result<i32> {
        let mut entry = code;
        while entry >= 0 {
            self.output_stack_location -= 1;
            self.output_stack[self.output_stack_location] = self.characters[entry as usize];
            entry = self.prefixes[entry as usize];
        }
        if self.previous_code != -1 && !added_unfinished_entry {
            self.add_entry(
                self.previous_code,
                self.output_stack[self.output_stack_location],
            )?;
        }
        self.previous_code = code;
        self.previous_code_first_char = self.output_stack[self.output_stack_location];
        Ok(self.output_stack_location as i32)
    }

    fn decompress_next_symbol(&mut self) -> io::Result<i32> {
        let code = self.read_next_code()?;
        if code < 0 {
            return Ok(-1);
        }
        if self.block_mode && code == self.clear_code {
            self.clear_entries();
            self.re_align_reading()?;
            self.code_size = DEFAULT_CODE_SIZE;
            self.previous_code = -1;
            return Ok(0);
        }
        let mut added_unfinished_entry = false;
        if code == self.table_size {
            self.add_repeat_of_previous_code()?;
            added_unfinished_entry = true;
        } else if code > self.table_size {
            return Err(io::Error::other(format!(
                "Invalid {} bit code 0x{code:x}",
                self.code_size
            )));
        }
        self.expand_code_to_output_stack(code, added_unfinished_entry)
    }

    fn read_from_stack(&mut self, b: &mut [u8]) -> usize {
        let remaining_in_stack = self.output_stack.len() - self.output_stack_location;
        if remaining_in_stack > 0 {
            let n = remaining_in_stack.min(b.len());
            let from = self.output_stack_location;
            b[..n].copy_from_slice(&self.output_stack[from..from + n]);
            self.output_stack_location += n;
            return n;
        }
        0
    }
}

impl<R: Read> Read for ZCompressorInputStream<R> {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        if b.is_empty() {
            return Ok(0);
        }
        let mut bytes_read = self.read_from_stack(b);
        while b.len() - bytes_read > 0 {
            let result = self.decompress_next_symbol()?;
            if result < 0 {
                return Ok(bytes_read);
            }
            bytes_read += self.read_from_stack(&mut b[bytes_read..]);
        }
        Ok(bytes_read)
    }
}
