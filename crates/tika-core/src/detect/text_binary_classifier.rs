// SPDX-License-Identifier: Apache-2.0

//! Port of `org.apache.tika.detect.TextBinaryClassifier`.
//!
//! Decides whether magic-less bytes are text or binary: a binned logistic
//! model (a scorecard) over byte statistics of the prefix (control-byte
//! classes, NUL structure, printable runs, line shape, byte-class
//! periodicity, entropy, UTF-8 validity, UTF-16 plausibility). The model
//! arrays are generated in Java; they are copied verbatim.
//!
//! The arithmetic follows Java's `double` operations step by step
//! (`Math.log(x) / Math.log(2)` rather than `log2`), so the features land
//! in the same bins.

/// Shortest input the model decides.
pub const MIN_LENGTH: usize = 16;

const NFEAT: usize = 35;

const LAGS: [usize; 5] = [1, 2, 4, 8, 16];

/// `true` if the bytes are printable ASCII or the model reads them as
/// text; `false` for binary or input under `MIN_LENGTH`.
pub fn is_text(data: &[u8]) -> bool {
    if data.len() < MIN_LENGTH {
        return false;
    }
    // printable ASCII only: text by definition
    is_printable_ascii(data) || probability(data) >= THRESHOLD
}

fn is_printable_ascii(data: &[u8]) -> bool {
    data.iter()
        .all(|&c| !(c >= 0x7F || (c < 0x20 && c != 9 && c != 10 && c != 12 && c != 13)))
}

/// Estimated probability that the bytes are text.
pub fn probability(data: &[u8]) -> f64 {
    if data.is_empty() {
        return 0.0;
    }
    score(&features(data))
}

/// `score(f)`: the logistic model over a feature vector.
pub fn score(f: &[f64; NFEAT]) -> f64 {
    let mut z = INTERCEPT;
    for j in 0..NFEAT {
        z += WEIGHTS[j][bin(EDGES[j], f[j])];
    }
    1.0 / (1.0 + (-z).exp())
}

/// Number of interior edges <= x, as the trainer bins.
fn bin(interior: &[f64], x: f64) -> usize {
    interior.iter().take_while(|&&e| e <= x).count()
}

fn texty(c: u8) -> bool {
    c == 9 || c == 10 || c == 13 || (0x20..0x7F).contains(&c) || c >= 0x80
}

fn ascii_printable(c: u8) -> bool {
    c == 9 || c == 10 || c == 13 || (0x20..0x7F).contains(&c)
}

/// 0 NUL, 1 control, 2 other ASCII, 3 high byte.
fn class(c: u8) -> usize {
    if c == 0 {
        0
    } else if (c < 0x20 && c != 9 && c != 10 && c != 13 && c != 12) || c == 0x7F {
        1
    } else if c < 0x80 {
        2
    } else {
        3
    }
}

fn u16_text(u: u32) -> bool {
    u == 9
        || u == 10
        || u == 13
        || (0x20..0x7F).contains(&u)
        || (0xA0..0x2C00).contains(&u)
        || (0x3000..0xA000).contains(&u)
        || (0xAC00..0xD7A4).contains(&u)
        || (0xFF00..0xFFF0).contains(&u)
}

/// Java `Math.log(x) / Math.log(2)`.
fn log2_java(x: f64) -> f64 {
    x.ln() / 2f64.ln()
}

/// The feature vector in `FEATURES` order; the definitions match the
/// trainer exactly.
pub fn features(b: &[u8]) -> [f64; NFEAT] {
    let n = b.len();
    let nd = n as f64;
    let mut h = [0i64; 256];
    let mut nul_pos4 = [0i64; 4];
    let mut cls = [0i64; 4];
    let mut agree = [0i64; LAGS.len()];
    let mut u16ok = [0i64; 2];
    let mut u16asc = [0i64; 2];
    let mut nul_runs = 0i64;
    let mut nul_run_max = 0i64;
    let mut nul_run_tot = 0i64;
    let mut nul_after_str = 0i64;
    let mut nul_str = 0i64;
    let mut run = 0i64;
    let mut t_run = 0i64;
    let mut a_run = 0i64;
    let mut last_texty_run = 0i64;
    let mut cov8a = 0i64;
    let mut bs_ctx = 0i64;
    let mut nl = 0i64;
    let mut line_max = 0i64;
    let mut cur = 0i64;
    let mut lsum = 0f64;
    let mut lsq = 0f64;
    let mut lcount = 0i64;
    for i in 0..n {
        let c = b[i];
        h[usize::from(c)] += 1;
        let k = class(c);
        cls[k] += 1;
        for (l, &lag) in LAGS.iter().enumerate() {
            if i >= lag && class(b[i - lag]) == k {
                agree[l] += 1;
            }
        }
        if c == 0 {
            nul_pos4[i & 3] += 1;
            if run == 0 {
                nul_runs += 1;
                if t_run >= 4 {
                    nul_after_str += 1;
                }
                last_texty_run = t_run;
            }
            run += 1;
        } else if run > 0 {
            nul_run_tot += run;
            nul_run_max = nul_run_max.max(run);
            if last_texty_run >= 4 && texty(c) {
                nul_str += 1;
            }
            run = 0;
        }
        if c != 0 && texty(c) {
            t_run += 1;
        } else {
            t_run = 0;
        }
        if ascii_printable(c) {
            a_run += 1;
        } else {
            if a_run >= 8 {
                cov8a += a_run;
            }
            a_run = 0;
        }
        if c == 8 {
            let pv = if i > 0 { b[i - 1] } else { 0 };
            let nx = if i + 1 < n { b[i + 1] } else { 0 };
            if (pv == 8 || (pv != 0 && texty(pv))) && (nx == 8 || (nx != 0 && texty(nx))) {
                bs_ctx += 1;
            }
        }
        if c == b'\n' {
            nl += 1;
        }
        if c == b'\n' || (c == b'\r' && (i + 1 >= n || b[i + 1] != b'\n')) {
            lsum += cur as f64;
            lsq += cur as f64 * cur as f64;
            lcount += 1;
            line_max = line_max.max(cur);
            cur = 0;
        } else if c != b'\r' {
            cur += 1;
        }
        if i & 1 == 1 {
            let lo = u32::from(b[i - 1]);
            let c32 = u32::from(c);
            let le = lo | c32 << 8;
            let be = lo << 8 | c32;
            if u16_text(le) {
                u16ok[0] += 1;
            }
            if u16_text(be) {
                u16ok[1] += 1;
            }
            if c == 0 && ascii_printable(b[i - 1]) {
                u16asc[0] += 1;
            }
            if lo == 0 && ascii_printable(c) {
                u16asc[1] += 1;
            }
        }
    }
    if run > 0 {
        nul_run_tot += run;
        nul_run_max = nul_run_max.max(run);
    }
    if a_run >= 8 {
        cov8a += a_run;
    }
    line_max = line_max.max(cur);
    lsum += cur as f64;
    lsq += cur as f64 * cur as f64;
    lcount += 1;

    let (u8ok, u8bad) = utf8_counts(b);

    let nul = h[0];
    let hi = cls[3];
    let c0: i64 = (1..32usize)
        .filter(|&c| ![9, 10, 13, 12, 8, 27].contains(&c))
        .map(|c| h[c])
        .sum();
    let c1: i64 = h[0x80..0xA0].iter().sum();
    let mut ent = 0f64;
    let mut distinct = 0i64;
    let mut top = 0i64;
    for (c, &count) in h.iter().enumerate() {
        if count > 0 {
            distinct += 1;
            let p = count as f64 / nd;
            ent -= p * p.ln() / 2f64.ln();
            if c != 32 && c != 10 && c != 13 && c != 9 {
                top = top.max(count);
            }
        }
    }
    let mut exp = 0f64;
    for &k in &cls {
        // Math.pow(x, 2) is exact for squares.
        let r = k as f64 / nd;
        exp += r * r;
    }
    let lm = lsum / lcount as f64;
    let units = n / 2;
    let mut ac = [0f64; LAGS.len()];
    for (l, &lag) in LAGS.iter().enumerate() {
        let m = n.saturating_sub(lag);
        ac[l] = if m == 0 {
            0.0
        } else {
            agree[l] as f64 / m as f64 - exp
        };
    }
    let nm2 = (nul_pos4[0] + nul_pos4[2]).max(nul_pos4[1] + nul_pos4[3]);
    let nm4 = nul_pos4[0]
        .max(nul_pos4[1])
        .max(nul_pos4[2].max(nul_pos4[3]));
    let per_run = |x: i64| {
        if nul_runs == 0 {
            0.0
        } else {
            x as f64 / nul_runs as f64
        }
    };
    [
        log2_java(nd),
        nul as f64 / nd,
        h[8] as f64 / nd,
        h[27] as f64 / nd,
        c0 as f64 / nd,
        h[0x7F] as f64 / nd,
        c1 as f64 / nd,
        h[0xFF] as f64 / nd,
        hi as f64 / nd,
        (h[8] + h[27] + c0 + h[0x7F]) as f64 / nd,
        nul_runs as f64 * 1024.0 / nd,
        nul_run_max as f64,
        per_run(nul_run_tot),
        if nul == 0 {
            0.5
        } else {
            nm2 as f64 / nul as f64
        },
        if nul == 0 {
            0.25
        } else {
            nm4 as f64 / nul as f64
        },
        per_run(nul_after_str),
        per_run(nul_str),
        cov8a as f64 / nd,
        nl as f64 * 1024.0 / nd,
        lm,
        (lsq / lcount as f64 - lm * lm).max(0.0).sqrt(),
        line_max as f64,
        if h[8] == 0 {
            0.0
        } else {
            bs_ctx as f64 / h[8] as f64
        },
        ac[0],
        ac[1],
        ac[2],
        ac[3],
        ac[4],
        ent,
        distinct as f64,
        top as f64 / nd,
        if hi == 0 {
            1.0
        } else {
            u8ok as f64 / (u8ok + u8bad) as f64
        },
        u8bad as f64 * 1024.0 / nd,
        if units == 0 {
            0.0
        } else {
            u16ok[0].max(u16ok[1]) as f64 / units as f64
        },
        if units == 0 {
            0.0
        } else {
            u16asc[0].max(u16asc[1]) as f64 / units as f64
        },
    ]
}

/// Bytes in valid (or end-truncated) UTF-8 sequences, and invalid lead or
/// sequence bytes.
fn utf8_counts(b: &[u8]) -> (i64, i64) {
    let n = b.len();
    let mut u8ok = 0i64;
    let mut u8bad = 0i64;
    let mut i = 0;
    while i < n {
        let c = b[i];
        if c < 0x80 {
            i += 1;
            continue;
        }
        let k = if (0xF0..=0xF4).contains(&c) {
            3
        } else if (0xE0..=0xF4).contains(&c) {
            2
        } else if (0xC2..0xE0).contains(&c) {
            1
        } else {
            0
        };
        if k == 0 {
            u8bad += 1;
            i += 1;
            continue;
        }
        if i + k >= n {
            // sequence cut by the end of the prefix
            u8ok += (n - i) as i64;
            break;
        }
        if b[i + 1..=i + k].iter().all(|&x| x & 0xC0 == 0x80) {
            u8ok += k as i64 + 1;
            i += k + 1;
        } else {
            u8bad += 1;
            i += 1;
        }
    }
    (u8ok, u8bad)
}

// Generated by the Java training scripts (35 features, 8 quantile bins);
// copied from TextBinaryClassifier.java, do not edit by hand.

#[rustfmt::skip]
static EDGES: [&[f64]; NFEAT] = [
    &[ // logn
            5.754887502163469, 7.149747119504682, 8.396604781181859, 9.505811553919594, 10.689997971419444,
            11.870846298570346, 13.406005627992485
    ],
    &[ // nul
            0.019995632340095118, 0.39709629708827826
    ],
    &[ // bs
            0.004129666834030079
    ],
    &[ // esc
            0.002523128679562658
    ],
    &[ // c0
            0.0568959761244983, 0.1076923076923077
    ],
    &[ // del
            0.001491465316532892
    ],
    &[ // c1
            0.001404371180760891, 0.03362508201802201, 0.122322099538035
    ],
    &[ // ff
            0.00473533621330323
    ],
    &[ // hi
            0.0038095238095238095, 0.046875, 0.22629537237525812, 0.4921052631578947, 0.6565917638464245
    ],
    &[ // ctlNoNul
            0.006213592366837315, 0.07654376183463077, 0.12507791780548536
    ],
    &[ // nulRuns
            8.258064516129032, 87.31782945736434
    ],
    &[ // nulRunMax
            1.0, 6.0
    ],
    &[ // nulRunMean
            1.0, 2.2860107190286474
    ],
    &[ // nulMod2
            0.5116279069767442, 0.6199380165289257
    ],
    &[ // nulMod4
            0.2769366379930956, 0.4
    ],
    &[ // nulAfterStr
            0.3915307971014493
    ],
    &[ // nulStr
            0.28871331948096
    ],
    &[ // cov8a
            0.06691937157305528, 0.3911804509845034, 0.8625976971706535, 0.9880588755860057
    ],
    &[ // nlKB
            4.308630945998772, 11.407705673074272, 19.729053904812396, 28.779619808866116, 50.25766871165644
    ],
    &[ // lineMean
            14.766729152465349, 24.37291666666667, 34.875, 46.0, 65.0, 106.66641025641026, 203.703125
    ],
    &[ // lineStd
            4.499728862888747, 14.648999369161627, 24.874367443102166, 38.066371371830726, 62.818474464887444,
            124.01573926622027
    ],
    &[ // lineMax
            34.0, 63.0, 89.0, 138.0, 236.0, 437.0, 842.0
    ],
    &[ // bsCtx
            0.5
    ],
    &[ // ac1
            -0.014645433732129898, -6.090915087741955e-06, 0.0, 0.001156642184634793, 0.02923237875234655,
            0.1125418152391145, 0.23822469498055948
    ],
    &[ // ac2
            -0.0023151378088784383, 0.0, 0.005819579583405954, 0.05187415943023149, 0.14083653862136364,
            0.272730637787365
    ],
    &[ // ac4
            -0.003707768722685391, 0.0, 0.002868279756737202, 0.03738516597302008, 0.1123482449642961,
            0.2386099113685777
    ],
    &[ // ac8
            -0.0033944490193483015, 0.0, 0.0028463679233658723, 0.031422249339583846, 0.09236417472085226,
            0.21638970257424897
    ],
    &[ // ac16
            -0.0071732051701677915, 0.0, 0.0009436492081413839, 0.017246907046564786, 0.06897695306082857,
            0.18520800220809217
    ],
    &[ // ent
            3.2225571723615913, 4.033423537031595, 4.560147688419784, 4.886989850387823, 5.1522139434457435,
            5.4761576479361, 6.398792231420389
    ],
    &[ // distinct
            19.0, 33.0, 49.0, 64.0, 80.0, 108.0, 180.0
    ],
    &[ // topB
            0.034482758620689655, 0.05834046056850623, 0.07209393453379019, 0.08769149498151083,
            0.11184713998273697, 0.17624892670160258, 0.49778684328405964
    ],
    &[ // u8ok
            0.10157727153361344, 0.19414620217018846, 0.45454545454545453
    ],
    &[ // u8badKB
            0.4183080190778277, 38.12977237838997, 187.60011920317265, 423.73148812770967, 517.8892901075354
    ],
    &[ // u16
            0.5000750610134621, 0.7641788885433941, 0.8219416554456218, 0.9028357862511449, 0.9428571428571428,
            0.967741935483871, 0.9984012636289396
    ],
    &[ // u16asc
            0.002168507640888958, 0.037037037037037035
    ],
];

#[rustfmt::skip]
static WEIGHTS: [&[f64]; NFEAT] = [
    &[ // logn
            -0.2310552191574832, -0.21454777147190596, -0.18720285013968138, 0.04043538182810273,
            -0.0011347842473640145, 0.5098808748046423, 0.029937496947774873, -0.19424181002493615
    ],
    &[ // nul
            -0.5534189838509629, -0.08852605572828375, 0.3940163581184254
    ],
    &[ // bs
            0.941705619863977, -1.1896343013248327
    ],
    &[ // esc
            0.36700426674966113, -0.6149329482105139
    ],
    &[ // c0
            1.287796145711941, -0.5192731668499568, -1.0164516603229834
    ],
    &[ // del
            0.586816300178283, -0.8347449816391818
    ],
    &[ // c1
            1.3015976755135448, 0.2136216550141253, -0.5161059143125614, -1.2470420976759873
    ],
    &[ // ff
            0.12174317826350628, -0.3696718597243321
    ],
    &[ // hi
            0.14965444085693166, 0.39476484585952565, 0.49127485791474845, -0.6483281868735459,
            -0.6504227957585362, 0.015128156540113825
    ],
    &[ // ctlNoNul
            1.4289802643302496, -0.517994133979678, -0.7021363665739889, -0.4567784452375745
    ],
    &[ // nulRuns
            -0.2564679234529926, -0.18592516182962976, 0.19446440382178015
    ],
    &[ // nulRunMax
            1.9328632906237004, -0.31834881031328466, -1.8624431617713795
    ],
    &[ // nulRunMean
            1.9328632906237004, -0.5923858075934905, -1.5884061644911696
    ],
    &[ // nulMod2
            -0.099713586614645, 0.0553038928090881, -0.2035189876553327
    ],
    &[ // nulMod4
            -0.24256003738837195, -0.48982048848977344, 0.4844518444172544
    ],
    &[ // nulAfterStr
            -0.48829944089571653, 0.2403707594349252
    ],
    &[ // nulStr
            -0.9037103991283869, 0.6557817176675811
    ],
    &[ // cov8a
            -0.6880486969786129, -0.49266761809079457, -0.922031077877108, 0.06470512914568709,
            1.790113582340125
    ],
    &[ // nlKB
            -0.9060205391104922, -0.9380839356393983, -0.16574032676983722, 0.15709931992082168,
            0.6350006412382854, 0.9698161588998079
    ],
    &[ // lineMean
            0.5535694600631904, 0.14193797040403583, 0.38109679748301095, 0.48135015034424317,
            0.36036675494371245, -0.03584748431925305, -0.8152337160441433, -1.3151686143356447
    ],
    &[ // lineStd
            -0.7022035733239248, -0.017669433007049717, 0.17268461707830748, 0.4208108855370347,
            -0.0344312513639432, 0.2593099080938668, -0.3464298344751901
    ],
    &[ // lineMax
            -0.4337125077993913, -0.08815454486161163, 0.06141618379144683, -0.04202722613795733,
            0.07121522082134446, 0.26525175243975657, 0.12090224080376981, -0.20281980051821652
    ],
    &[ // bsCtx
            -0.4745241498412075, 0.22659546838031475
    ],
    &[ // ac1
            0.9940394538443768, 0.5541923503449178, 0.08048984474590326, -0.646209691683989,
            0.28041195331372165, -0.600813029811643, -0.4254032648676291, -0.48463629734650665
    ],
    &[ // ac2
            -0.028937001938560303, -0.2902408813910141, -0.41246666619131167, -0.2128073200748067,
            0.06428475002166702, 0.6435252301020274, -0.01128679198883952
    ],
    &[ // ac4
            -0.1963096243653022, -0.722004648858803, -0.5702104194327913, -0.3201496153710012,
            0.06811452345543635, 0.2946020742824756, 1.1980290288291586
    ],
    &[ // ac8
            -0.2737512069109041, -0.7329743062802071, -0.4364693017213012, 0.061542494945294283,
            0.0698718810231144, 0.3678820055016415, 0.6959697519815295
    ],
    &[ // ac16
            -0.12311810995138345, -0.3447769275861189, -0.15218494178719055, 0.30226365606927824,
            0.032025834015999774, 0.03991020286289722, -0.002048395084322618
    ],
    &[ // ent
            -0.31972906512940474, 0.6303748680407597, 0.21202965361914433, -0.1607538910083972,
            0.21406369819694765, 0.2975981081786166, -0.18325798844721863, -0.9382540649112939
    ],
    &[ // distinct
            -2.1659173174584496, -1.14341367167224, -0.38619106903632294, -0.1777969091663309,
            0.5302827815999743, 0.5894067720107392, 1.2356538328103999, 1.2700468994513778
    ],
    &[ // topB
            -1.5281763000720574, -0.5288595602473192, 0.1300143991973351, 0.7603002812320029, 0.53037160171491,
            0.8424515460638258, 0.6464507608068175, -1.1004814101563625
    ],
    &[ // u8ok
            -0.9270157212910567, -0.5388113512829429, 0.6593092993660308, 0.558589091747253
    ],
    &[ // u8badKB
            0.6191097559302005, 0.5257182368960559, 0.5988965161121214, -0.35933937610436184,
            -0.7089828107082297, -0.9233310035865361
    ],
    &[ // u16
            0.6021631366019026, 0.053120195059327815, -0.41057615520909246, -0.6069578121702731,
            -0.23291750610992767, 0.15458659610644337, 0.6607799310113494, -0.46812706675057586
    ],
    &[ // u16asc
            0.041099389670909856, -0.06469694129777277, -0.22433112983399436
    ],
];

const INTERCEPT: f64 = -0.3937321772678982;
/// Scores at or above this are text.
pub const THRESHOLD: f64 = 0.8377535594988522;

/// Feature names, in vector order.
#[rustfmt::skip]
pub const FEATURES: [&str; NFEAT] = [
    "logn", "nul", "bs", "esc", "c0", "del", "c1", "ff", "hi", "ctlNoNul", "nulRuns", "nulRunMax",
    "nulRunMean", "nulMod2", "nulMod4", "nulAfterStr", "nulStr", "cov8a", "nlKB", "lineMean", "lineStd",
    "lineMax", "bsCtx", "ac1", "ac2", "ac4", "ac8", "ac16", "ent", "distinct", "topB", "u8ok",
    "u8badKB", "u16", "u16asc"
];
