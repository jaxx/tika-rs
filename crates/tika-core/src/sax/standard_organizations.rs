// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.sax.StandardOrganizations`.

use std::collections::BTreeMap;
use std::sync::LazyLock;

/// Acronym and full name of each standard organization, as Java puts
/// them in its `TreeMap` (generated from Tika's map, in its key order).
const ORGANIZATIONS: &[(&str, &str)] = &[
    ("3GPP", "3rd Generation Partnership Project"),
    ("3GPP2", "3rd Generation Partnership Project 2"),
    (
        "A4L",
        "Access for Learning Community (formerly known as the Schools Interoperability Framework)",
    ),
    ("AAQG", "America's Aerospace Quality Group"),
    (
        "ACCSQ",
        "ASEAN Consultative Committee for Standards and Quality",
    ),
    ("ACI", "American Concrete Institute"),
    ("AES", "Audio Engineering Society"),
    (
        "AIDMO",
        "Arab Industrial Development and Mining Organization",
    ),
    ("AIIM", "Association for Information and Image Management"),
    ("AMN", "MERCOSUR Standardization Association"),
    ("ANSI", "American National Standards Institute"),
    ("ARSO", "African Regional Organization for Standarization"),
    (
        "ASAM",
        "Association for Automation and Measuring Systems - Automotive technology",
    ),
    (
        "ASHRAE",
        "American Society of Heating, Refrigerating and Air-Conditioning Engineers (ASHRAE is an international organization, despite its name)",
    ),
    (
        "ASME",
        "formerly The American Society of Mechanical Engineers",
    ),
    (
        "ASTM",
        "ASTM (American Society for Testing and Materials) International",
    ),
    ("ATIS", "Alliance for Telecommunications Industry Solutions"),
    ("AUTOSAR", "Automotive technology"),
    ("Accellera", "Accellera Organization"),
    (
        "BDT",
        "Bureau de développement des télécommunications, renamed ITU-D",
    ),
    (
        "BIPM, CGPM, and CIPM",
        "Bureau International des Poids et Mesures and the related organizations established under the Metre Convention of 1875.",
    ),
    ("BSI", "British Standards Institution aka BSI Group"),
    (
        "CCIR",
        "Comité Consultatif International pour la Radio, a forerunner of the ITU-R",
    ),
    (
        "CCITT",
        "Comité Consultatif International Téléphonique et Télégraphique, renamed ITU-T in 1993",
    ),
    ("CCSDS", "Consultative Committee for Space Data Sciences"),
    ("CEN", "European Committee for Standardization"),
    (
        "CENELEC",
        "European Committee for Electrotechnical Standardization",
    ),
    ("CFA", "Compact flash association"),
    (
        "CISPR",
        "International Special Committee on Radio Interference",
    ),
    ("COPANT", "Pan American Standards Commission"),
    (
        "CROSQ",
        "CARICOM Regional Organization for Standards and Quality",
    ),
    ("CableLabs", "Cable Television Laboratories"),
    ("DCMI", "Dublin Core Metadata Initiative"),
    ("DMTF", "Distributed Management Task Force"),
    ("DStan", "UK Defence Standardization"),
    (
        "EASC",
        "Euro-Asian Council for Standardization, Metrology and Certification",
    ),
    ("EGA", "Enterprise Grid Alliance"),
    (
        "EKOenergy",
        "EKOenergy Network managed by environmental NGOs",
    ),
    ("ETSI", "European Telecommunications Standards Institute"),
    (
        "Ecma International",
        "Ecma International (previously called ECMA)",
    ),
    ("FAI", "Fédération Aéronautique Internationale"),
    ("FAO", "Food and Agriculture Organization"),
    ("GGF", "Global Grid Forum"),
    (
        "GS1",
        "Global supply chain standards (identification numbers, barcodes, electronic commerce transactions, RFID)",
    ),
    ("GlobalPlatform", "Secure element and TEE standards"),
    ("HFSB", "Hedge Fund Standards Board"),
    ("HGI", "Home Gateway Initiative"),
    ("IATA", "International Air Transport Association"),
    ("IAU", "International Arabic Union"),
    ("IAU*", "International Arabic Union"),
    ("ICAO", "International Civil Aviation Organization"),
    ("IEC", "International Electrotechnical Commission"),
    ("IEEE", "Institute of Electrical and Electronics Engineers"),
    ("IEEE-SA", "IEEE Standards Association"),
    ("IETF", "Internet Engineering Task Force"),
    (
        "IFOAM",
        "International Federation of Organic Agriculture Movements",
    ),
    ("IFSWF", "International Forum of Sovereign Wealth Funds"),
    ("IMO", "International Maritime Organization"),
    ("IMS", "IMS Global Learning Consortium"),
    ("IPTC", "International Press Telecommunications Council"),
    (
        "IRMM",
        "Institute for Reference Materials and Measurements (European Union)",
    ),
    ("ISO", "International Organization for Standardization"),
    ("ITU", "The International Telecommunication Union"),
    ("ITU-D", "ITU Telecom Development (formerly known as BDT)"),
    (
        "ITU-R",
        "ITU Radiocommunications Sector (formerly known as CCIR)",
    ),
    (
        "ITU-T",
        "ITU Telecommunications Sector (formerly known as CCITT)",
    ),
    ("IUPAC", "International Union of Pure and Applied Chemistry"),
    ("Liberty Alliance", "Liberty Alliance"),
    ("Media Grid", "Media Grid Standards Organization"),
    (
        "NACE International",
        "Formerly known as National Association of Corrosion Engineers",
    ),
    ("NIST", "National Institute of Standards and Technology"),
    (
        "OASIS",
        "Organization for the Advancement of Structured Information Standards",
    ),
    ("OGC", "Open Geospatial Consortium"),
    (
        "OGF",
        "Open Grid Forum (merger of Global Grid Forum (GGF) and Enterprise Grid Alliance (EGA))",
    ),
    (
        "OHICC",
        "Organization of Hotel Industry Classification & Certification",
    ),
    ("OMA", "Open Mobile Alliance"),
    ("OMG", "Object Management Group"),
    ("OSGi", "OSGi Alliance"),
    ("OTA", "OpenTravel Alliance"),
    (
        "OpenTravel Alliance",
        "OpenTravel Alliance (previously known as OTA)",
    ),
    ("PASC", "Pacific Area Standards Congress"),
    ("PESC", "P20 Education Standards Council[1]"),
    ("RoyalCert", "RoyalCert International Registrars"),
    (
        "SADCSTAN",
        "Southern African Development Community (SADC) Cooperation in Standarization",
    ),
    ("SAI", "Social Accountability International"),
    ("SDA", "Secure Digital Association"),
    (
        "SMPTE",
        "Society of Motion Picture and Television Engineers",
    ),
    ("SNIA", "Storage Networking Industry Association"),
    ("SSDA", "Solid State Drive Alliance"),
    ("TIA", "Telecommunications Industry Association"),
    ("TM Forum", "Telemanagement Forum"),
    ("The Open Group", "The Open Group"),
    ("UIC", "International Union of Railways"),
    ("UL", "Underwriters Laboratories"),
    ("UPU", "Universal Postal Union"),
    ("URS", "United Registrar of Systems, UK"),
    ("W3C", "World Wide Web Consortium"),
    ("WHO", "World Health Organization"),
    ("WMO", "World Meteorological Organization"),
    ("WSA", "Website Standards Association"),
    ("XSF", "The XMPP Standards Foundation"),
];

static MAP: LazyLock<BTreeMap<&'static str, &'static str>> =
    LazyLock::new(|| ORGANIZATIONS.iter().copied().collect());

/// `getOrganizations()`: acronym → full name, in key order (Java's
/// `TreeMap`; the keys are ASCII, so byte order is Java's order).
pub fn standard_organizations() -> &'static BTreeMap<&'static str, &'static str> {
    &MAP
}

/// `getOrganzationsRegex()`: the acronyms as one alternation group, in key
/// order and not escaped (as Java: `"IAU*"` is a pattern).
pub fn standard_organizations_regex() -> String {
    let keys: Vec<&str> = MAP.keys().copied().collect();
    format!("({})", keys.join("|"))
}
