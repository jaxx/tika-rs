// SPDX-License-Identifier: Apache-2.0

//! Ports of `org.apache.tika.parser.strings.StringsConfig` and
//! `StringsEncoding`.

use std::fmt;

/// `StringsEncoding`: the character encoding of the strings the `strings`
/// command looks for (its `-e` option).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StringsEncoding {
    /// `s`, the default
    #[default]
    Single7Bit,
    /// `S`
    Single8Bit,
    /// `b`
    Bigendian16Bit,
    /// `l`
    Littleendian16Bit,
    /// `B`
    Bigendian32Bit,
    /// `L`
    Littleendian32Bit,
}

impl StringsEncoding {
    /// `get()`: the `-e` option's letter.
    pub fn get(self) -> char {
        match self {
            StringsEncoding::Single7Bit => 's',
            StringsEncoding::Single8Bit => 'S',
            StringsEncoding::Bigendian16Bit => 'b',
            StringsEncoding::Littleendian16Bit => 'l',
            StringsEncoding::Bigendian32Bit => 'B',
            StringsEncoding::Littleendian32Bit => 'L',
        }
    }

    /// `valueOf(name)`: the constant's Java name, as JSON config spells it.
    pub fn value_of(name: &str) -> Option<Self> {
        Some(match name {
            "SINGLE_7_BIT" => StringsEncoding::Single7Bit,
            "SINGLE_8_BIT" => StringsEncoding::Single8Bit,
            "BIGENDIAN_16_BIT" => StringsEncoding::Bigendian16Bit,
            "LITTLEENDIAN_16_BIT" => StringsEncoding::Littleendian16Bit,
            "BIGENDIAN_32_BIT" => StringsEncoding::Bigendian32Bit,
            "LITTLEENDIAN_32_BIT" => StringsEncoding::Littleendian32Bit,
            _ => return None,
        })
    }
}

/// `toString()`: the encoding's description.
impl fmt::Display for StringsEncoding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            StringsEncoding::Single7Bit => "single-7-bit-byte",
            StringsEncoding::Single8Bit => "single-8-bit-byte",
            StringsEncoding::Bigendian16Bit => "16-bit bigendian",
            StringsEncoding::Littleendian16Bit => "16-bit littleendian",
            StringsEncoding::Bigendian32Bit => "32-bit bigendian",
            StringsEncoding::Littleendian32Bit => "32-bit littleendian",
        })
    }
}

/// `StringsConfig`: how [`StringsParser`](super::StringsParser) runs the
/// `strings` and `file` commands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StringsConfig {
    strings_path: String,
    file_path: String,
    min_length: i32,
    encoding: StringsEncoding,
    timeout_millis: i64,
}

impl Default for StringsConfig {
    fn default() -> Self {
        StringsConfig {
            strings_path: String::new(),
            file_path: String::new(),
            min_length: 4,
            encoding: StringsEncoding::Single7Bit,
            timeout_millis: 120_000,
        }
    }
}

impl StringsConfig {
    /// `new StringsConfig()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `getStringsPath`: the `strings` installation folder.
    pub fn get_strings_path(&self) -> &str {
        &self.strings_path
    }

    /// `setStringsPath`: a folder, given a trailing separator if it lacks
    /// one. Operator-only: never let an untrusted user set this.
    pub fn set_strings_path(&mut self, strings_path: &str) {
        let mut path = strings_path.to_string();
        if !path.is_empty() && !path.ends_with(std::path::MAIN_SEPARATOR) {
            path.push(std::path::MAIN_SEPARATOR);
        }
        self.strings_path = path;
    }

    /// `getFilePath`: the `file` command.
    pub fn get_file_path(&self) -> &str {
        &self.file_path
    }

    /// `setFilePath`. Operator-only.
    pub fn set_file_path(&mut self, file_path: &str) {
        self.file_path = file_path.to_string();
    }

    /// `getMinLength`: the minimum sequence length (characters) to print.
    pub fn get_min_length(&self) -> i32 {
        self.min_length
    }

    /// `setMinLength`.
    ///
    /// # Panics
    /// Below 1 (Java's `IllegalArgumentException`).
    pub fn set_min_length(&mut self, min_length: i32) {
        assert!(min_length >= 1, "Invalid minimum length");
        self.min_length = min_length;
    }

    /// `getEncoding`
    pub fn get_encoding(&self) -> StringsEncoding {
        self.encoding
    }

    /// `setEncoding`
    pub fn set_encoding(&mut self, encoding: StringsEncoding) {
        self.encoding = encoding;
    }

    /// `getTimeoutMillis`: how long to wait for `strings`.
    pub fn get_timeout_millis(&self) -> i64 {
        self.timeout_millis
    }

    /// `setTimeoutMillis`.
    ///
    /// # Panics
    /// Below 1 (Java's `IllegalArgumentException`).
    pub fn set_timeout_millis(&mut self, timeout_millis: i64) {
        assert!(timeout_millis >= 1, "Invalid timeout");
        self.timeout_millis = timeout_millis;
    }
}
