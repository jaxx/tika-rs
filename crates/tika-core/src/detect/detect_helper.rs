// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.detect.DetectHelper`: detection over the first
//! bytes of a stream only, and the metadata that tells detectors the
//! content was cut.

use std::io::{self, Read};

use crate::io::TikaInputStream;
use crate::metadata::{Metadata, tika_core_properties};

/// `getStreamForDetectionOnly(stream, maxLength, metadata)`: the first
/// `max_length` bytes of `stream` as a new stream.
/// [`DETECTION_CONTENT_LENGTH`](tika_core_properties::DETECTION_CONTENT_LENGTH)
/// gets how many there were, and
/// [`TRUNCATED_CONTENT_FOR_DETECTION`](tika_core_properties::TRUNCATED_CONTENT_FOR_DETECTION)
/// is set when the stream had more.
pub fn get_stream_for_detection_only(
    stream: &mut dyn Read,
    max_length: usize,
    metadata: &mut Metadata,
) -> io::Result<TikaInputStream> {
    // BoundedInputStream(maxLength + 1, stream)
    let mut bytes = Vec::with_capacity(max_length.min(8192));
    let mut buffer = [0u8; 4096];
    while bytes.len() < max_length {
        let want = buffer.len().min(max_length - bytes.len());
        let n = stream.read(&mut buffer[..want])?;
        if n == 0 {
            break;
        }
        bytes.extend_from_slice(&buffer[..n]);
    }
    // more data means it was truncated
    let truncated = bytes.len() == max_length && {
        let mut one = [0u8; 1];
        loop {
            match stream.read(&mut one) {
                Ok(n) => break n == 1,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            }
        }
    };
    metadata.set_int(
        &tika_core_properties::DETECTION_CONTENT_LENGTH,
        i32::try_from(bytes.len()).unwrap_or(i32::MAX),
    );
    if truncated {
        metadata.set_bool(&tika_core_properties::TRUNCATED_CONTENT_FOR_DETECTION, true);
    }
    Ok(TikaInputStream::from_bytes(bytes))
}

/// `isContentTruncatedForDetection(metadata)`.
pub fn is_content_truncated_for_detection(metadata: &Metadata) -> bool {
    // Boolean.parseBoolean
    metadata
        .get(&tika_core_properties::TRUNCATED_CONTENT_FOR_DETECTION)
        .is_some_and(|v| v.eq_ignore_ascii_case("true"))
}

/// `getDetectionContentLength(metadata)`: -1 when unknown.
pub fn get_detection_content_length(metadata: &Metadata) -> i32 {
    metadata
        .get_int(&tika_core_properties::DETECTION_CONTENT_LENGTH)
        .unwrap_or(-1)
}
