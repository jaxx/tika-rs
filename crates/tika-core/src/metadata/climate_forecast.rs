// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.metadata.ClimateForecast`.
//!
//! Met keys from NCAR CCSM files in the Climate Forecast Convention. Key
//! suffixes are the external convention's own attribute names, verbatim (not
//! Tika-coined) — some contain underscores per that convention — under the
//! `cf:` namespace: bare generic tokens (`comment`, `source`, `history`) would
//! collide indistinguishably in the global keyspace (TIKA-4816 round-3
//! review).

use super::Property;

pub const PREFIX: &str = "cf:";

properties! {
    PROGRAM_ID = Property::external_text("cf:prg_ID");
    COMMAND_LINE = Property::external_text("cf:cmd_ln");
    HISTORY = Property::external_text_bag("cf:history");
    TABLE_ID = Property::external_text("cf:table_id");
    INSTITUTION = Property::external_text("cf:institution");
    SOURCE = Property::external_text("cf:source");
    CONTACT = Property::external_text("cf:contact");
    PROJECT_ID = Property::external_text("cf:project_id");
    CONVENTIONS = Property::external_text("cf:Conventions");
    REFERENCES = Property::external_text("cf:references");
    ACKNOWLEDGEMENT = Property::external_text("cf:acknowledgement");
    REALIZATION = Property::external_text("cf:realization");
    EXPERIMENT_ID = Property::external_text("cf:experiment_id");
    COMMENT = Property::external_text("cf:comment");
    MODEL_NAME_ENGLISH = Property::external_text("cf:model_name_english");
}
