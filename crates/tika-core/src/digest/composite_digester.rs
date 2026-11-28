// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.digest.CompositeDigester`.

use std::io::{self, Write};
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};

use crate::digest::Digester;
use crate::digest::digest_sink::{DigestSink, DigestSinkBody, Publish, SinkControl};
use crate::io::{Closer, TikaInputStream};
use crate::metadata::Metadata;
use crate::parser::ParseContext;

/// `CompositeDigester`: runs each digester in turn.
pub struct CompositeDigester {
    digesters: Vec<Box<dyn Digester>>,
}

impl CompositeDigester {
    /// `new CompositeDigester(digesters...)`.
    pub fn new(digesters: Vec<Box<dyn Digester>>) -> Self {
        CompositeDigester { digesters }
    }
}

impl Digester for CompositeDigester {
    fn digest(
        &self,
        tis: &mut TikaInputStream,
        metadata: &mut Metadata,
        context: &ParseContext,
    ) -> io::Result<()> {
        for digester in &self.digesters {
            digester.digest(tis, metadata, context)?;
        }
        Ok(())
    }

    /// Fans each write out to every child's sink; commit and close reach
    /// them all. When a child's sink cannot be made, the ones made already
    /// are released (uncommitted, so they publish nothing).
    fn digest_sink(&self, context: &ParseContext) -> io::Result<DigestSink<'_>> {
        let mut sinks = Vec::with_capacity(self.digesters.len());
        for digester in &self.digesters {
            match digester.digest_sink(context) {
                Ok(sink) => sinks.push(sink),
                Err(e) => {
                    let mut closer = Closer::new();
                    for sink in &mut sinks {
                        closer.close(|| sink.release());
                    }
                    // Java attaches a close failure to `e` as suppressed
                    if let Err(close) = closer.finish() {
                        log::debug!("suppressed close failure: {close}");
                    }
                    return Err(e);
                }
            }
        }
        Ok(DigestSink::new(FanOut { sinks }))
    }
}

struct FanOut<'a> {
    sinks: Vec<DigestSink<'a>>,
}

impl DigestSinkBody for FanOut<'_> {
    fn write(&mut self, buf: &[u8], _control: &mut SinkControl) -> io::Result<()> {
        for sink in &mut self.sinks {
            sink.write_all(buf)?;
        }
        Ok(())
    }

    fn finish(&mut self, publish: Publish<'_>) -> io::Result<()> {
        let Some((metadata, context)) = publish else {
            let mut closer = Closer::new();
            for sink in &mut self.sinks {
                closer.close(|| sink.release());
            }
            return closer.finish();
        };
        // a child that refuses to commit must not strand the others: this
        // sink is closed already, so nothing else will ever close them
        let committed = catch_unwind(AssertUnwindSafe(|| {
            for sink in &mut self.sinks {
                sink.commit();
            }
        }));
        let mut closer = Closer::new();
        for sink in &mut self.sinks {
            closer.close(|| sink.close(metadata, context));
        }
        if let Err(panic) = committed {
            // Java's finally: the commit failure wins over a close failure
            let _ = catch_unwind(AssertUnwindSafe(|| closer.finish()));
            resume_unwind(panic);
        }
        closer.finish()
    }
}
