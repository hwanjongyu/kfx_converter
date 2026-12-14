//! Kindle Word Wise Dictionary & Vocabulary Provider in Rust
//!
//! Provides a built-in, curated CEFR B2-C2 academic vocabulary database for zero-dependency
//! standalone operation matching Amazon Kindle's Word Wise system.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

pub const ENGLISH_STOPWORDS: &[&str] = &[
    "a",
    "about",
    "above",
    "after",
    "again",
    "against",
    "all",
    "am",
    "an",
    "and",
    "any",
    "are",
    "aren't",
    "as",
    "at",
    "be",
    "because",
    "been",
    "before",
    "being",
    "below",
    "between",
    "both",
    "but",
    "by",
    "can",
    "can't",
    "cannot",
    "could",
    "couldn't",
    "did",
    "didn't",
    "do",
    "does",
    "doesn't",
    "doing",
    "don't",
    "down",
    "during",
    "each",
    "few",
    "for",
    "from",
    "further",
    "had",
    "hadn't",
    "has",
    "hasn't",
    "have",
    "haven't",
    "having",
    "he",
    "he'd",
    "he'll",
    "he's",
    "her",
    "here",
    "here's",
    "hers",
    "herself",
    "him",
    "himself",
    "his",
    "how",
    "how's",
    "i",
    "i'd",
    "i'll",
    "i'm",
    "i've",
    "if",
    "in",
    "into",
    "is",
    "isn't",
    "it",
    "it's",
    "its",
    "itself",
    "let's",
    "me",
    "more",
    "most",
    "mustn't",
    "my",
    "myself",
    "no",
    "nor",
    "not",
    "of",
    "off",
    "on",
    "once",
    "only",
    "or",
    "other",
    "ought",
    "our",
    "ours",
    "ourselves",
    "out",
    "over",
    "own",
    "same",
    "shan't",
    "she",
    "she'd",
    "she'll",
    "she's",
    "should",
    "shouldn't",
    "so",
    "some",
    "such",
    "than",
    "that",
    "that's",
    "the",
    "their",
    "theirs",
    "them",
    "themselves",
    "then",
    "there",
    "there's",
    "these",
    "they",
    "they'd",
    "they'll",
    "they're",
    "they've",
    "this",
    "those",
    "through",
    "to",
    "too",
    "under",
    "until",
    "up",
    "very",
    "was",
    "wasn't",
    "we",
    "we'd",
    "we'll",
    "we're",
    "we've",
    "were",
    "weren't",
    "what",
    "what's",
    "when",
    "when's",
    "where",
    "where's",
    "which",
    "while",
    "who",
    "who's",
    "whom",
    "why",
    "why's",
    "with",
    "won't",
    "would",
    "wouldn't",
    "you",
    "you'd",
    "you'll",
    "you're",
    "you've",
    "your",
    "yours",
    "yourself",
    "yourselves",
];

/// High-frequency A1/A2 English base lemmas intentionally absent from (or unglossed in)
/// `wordwise_dict.bin`. Checked only when `VOCAB_MAP` misses so `VOCAB_MAP` entries are never masked.
pub const COMMON_ENGLISH_LEMMAS: &[&str] = &[
    "aid", "angry", "apply", "ask", "back", "bell", "bit", "box", "break", "bring", "build",
    "busy", "buy", "call", "car", "care", "carry", "cast", "change", "clean", "close", "come",
    "cook", "copy", "cross", "cry", "cut", "dance", "dirty", "discuss", "do", "drink", "drive",
    "dry", "easy", "eat", "end", "fade", "fall", "feel", "fill", "final", "find", "fly", "follow",
    "fry", "funny", "get", "give", "go", "grade", "happy", "hat", "hear", "heavy", "help", "hit",
    "hold", "hop", "hope", "hurry", "improve", "jump", "keep", "kick", "kill", "know", "lack",
    "laugh", "learn", "leave", "lie", "like", "live", "lock", "look", "lose", "lot", "love",
    "lucky", "make", "marry", "mass", "meet", "morning", "move", "need", "open", "pack", "pass",
    "pay", "pen", "phone", "pick", "plate", "play", "point", "pole", "pretty", "prime", "pull",
    "push", "put", "read", "ready", "rent", "reply", "ride", "rock", "roll", "rope", "run", "sack",
    "say", "scare", "see", "seem", "sell", "send", "set", "shade", "shine", "shop", "show", "sing",
    "sit", "slave", "sleep", "slope", "smile", "son", "spare", "stage", "stand", "start", "state",
    "stay", "step", "stop", "study", "suit", "supply", "swim", "take", "talk", "teach", "tell",
    "think", "trade", "try", "turn", "ugly", "use", "wait", "walk", "want", "wash", "wear", "win",
    "work", "worry", "write",
];

/// Short ambiguous acronyms present in `wordwise_dict.bin` (or common tech acronyms)
/// that must only match when written in all-uppercase (e.g., `"LED"`, `"LED's"`, `"APR"`).
pub const CASE_SENSITIVE_ACRONYMS: &[&str] = &[
    "abc", "abs", "api", "apr", "asap", "atm", "bbc", "bbq", "ceo", "cfo", "cli", "cpu", "cto",
    "diy", "dna", "dns", "dvd", "faq", "fbi", "fyi", "gdp", "gnp", "gps", "gpu", "gui", "hiv",
    "html", "http", "ibm", "icu", "ide", "ios", "irs", "isp", "json", "lan", "lcd", "led", "mba",
    "mph", "nasa", "nato", "pdf", "phd", "psi", "rna", "rom", "rpm", "sdk", "sim", "sms", "sql",
    "ssh", "ssl", "tls", "url", "usa", "usb", "vhs", "vip", "vpn", "xml",
];

pub const BUILTIN_VOCABULARY: &[(&str, u8, u32)] = &[
    // Difficulty 1 (GRE / CEFR C2 Rare & Arcane - shown at lowest slider 'Fewer Hints')
    ("abstruse", 1, 8435),
    ("acrimony", 1, 42592),
    ("amalgamate", 1, 16556),
    ("ameliorate", 1, 35386),
    ("anachronism", 1, 17750),
    ("anomalous", 1, 8502),
    ("arbitrate", 1, 15781),
    ("assiduous", 1, 34856),
    ("bathos", 1, 34892),
    ("belie", 1, 11857),
    ("bellwether", 1, 14092),
    ("bombastic", 1, 105389),
    ("calumny", 1, 15620),
    ("camphor", 1, 38030),
    ("castigate", 1, 15728),
    ("caterwaul", 1, 7989),
    ("chicanery", 1, 15772),
    ("chimerical", 1, 100161),
    ("coalesce", 1, 29181),
    ("cogent", 1, 14904),
    ("commensurate", 1, 42620),
    ("consecrate", 1, 19445),
    ("credulous", 1, 7696),
    ("debilitate", 1, 35231),
    ("decimate", 1, 1081),
    ("defalcation", 1, 105478),
    ("deleterious", 1, 737),
    ("delineate", 1, 13735),
    ("demagogue", 1, 40611),
    ("demur", 1, 32524),
    ("denigrate", 1, 31898),
    ("deprecate", 1, 19474),
    ("deride", 1, 20151),
    ("desiccate", 1, 108536),
    ("didactic", 1, 4065),
    ("dilatory", 1, 18677),
    ("dilettante", 1, 39444),
    ("disabuse", 1, 16327),
    ("discernment", 1, 24150),
    ("disingenuous", 1, 23874),
    ("disparage", 1, 18954),
    ("disseminate", 1, 29603),
    ("dissonance", 1, 102184),
    ("divisive", 1, 8343),
    ("dogmatic", 1, 23031),
    ("ebullient", 1, 21852),
    ("effluvium", 1, 79964),
    ("egalitarian", 1, 26870),
    ("egregious", 1, 36506),
    ("elucidate", 1, 36391),
    ("enervate", 1, 5573),
    ("engender", 1, 4276),
    ("equivocal", 1, 42463),
    ("ersatz", 1, 19557),
    ("erudite", 1, 23071),
    ("evanescent", 1, 36739),
    ("exacerbate", 1, 6368),
    ("exasperate", 1, 14883),
    ("excoriate", 1, 18199),
    ("exonerate", 1, 12254),
    ("extol", 1, 29354),
    ("fallacious", 1, 22001),
    ("fatuous", 1, 13840),
    ("fecund", 1, 16194),
    ("filibuster", 1, 20069),
    ("flout", 1, 29581),
    ("foment", 1, 30194),
    ("fulsome", 1, 13830),
    ("gainsay", 1, 41827),
    ("galvanize", 1, 37142),
    ("germane", 1, 36025),
    ("grandiloquent", 1, 15173),
    ("hackneyed", 1, 10508),
    ("halcyon", 1, 27242),
    ("headlong", 1, 19647),
    ("hebdomadal", 1, 105139),
    ("hedonist", 1, 42864),
    ("hegemony", 1, 10805),
    ("hermetic", 1, 3793),
    ("heterodox", 1, 25115),
    ("hillock", 1, 34195),
    ("homogenous", 1, 13584),
    ("hyperbole", 1, 18817),
    ("iconoclast", 1, 668),
    ("idiosyncratic", 1, 94350),
    ("impair", 1, 6851),
    ("impecunious", 1, 37531),
    ("impiety", 1, 24184),
    ("inchoate", 1, 10617),
    ("incontrovertible", 1, 30395),
    ("incredulous", 1, 32470),
    ("ingenuous", 1, 14362),
    ("inimical", 1, 2200),
    ("innovate", 1, 37825),
    ("insouciance", 1, 8071),
    ("instigate", 1, 9675),
    ("interminable", 1, 6624),
    ("inundate", 1, 22043),
    ("invidious", 1, 16850),
    ("irresolute", 1, 18362),
    ("jaundice", 1, 1306),
    ("jaundiced", 1, 19346),
    ("juxtapose", 1, 36183),
    ("lachrymose", 1, 14195),
    ("laudable", 1, 14417),
    ("lectern", 1, 8634),
    ("lugubrious", 1, 858),
    ("malediction", 1, 78859),
    ("maverick", 1, 36779),
    ("mendacious", 1, 35829),
    ("misanthrope", 1, 29802),
    ("munificent", 1, 36539),
    ("nadir", 1, 63630),
    ("nascent", 1, 64537),
    ("neophyte", 1, 49623),
    ("nullify", 1, 43304),
    ("obdurate", 1, 43251),
    ("obfuscate", 1, 56385),
    ("obstreperous", 1, 49459),
    ("oleaginous", 1, 104218),
    ("palliate", 1, 64223),
    ("panacea", 1, 65938),
    ("parsimonious", 1, 73758),
    ("parsimony", 1, 44441),
    ("paucity", 1, 76672),
    ("pellucid", 1, 63112),
    ("perfidious", 1, 70147),
    ("periphrastic", 1, 92192),
    ("perspicacious", 1, 44160),
    ("pervade", 1, 66335),
    ("phlegmatic", 1, 61131),
    ("piquant", 1, 53530),
    ("platitude", 1, 57036),
    ("preponderance", 1, 57763),
    ("prescient", 1, 46334),
    ("probity", 1, 74958),
    ("profligate", 1, 68333),
    ("propitious", 1, 53801),
    ("puerile", 1, 47885),
    ("pugnacious", 1, 54279),
    ("punctilious", 1, 56105),
    ("pusillanimous", 1, 76529),
    ("quixotic", 1, 55707),
    ("recant", 1, 77260),
    ("recondite", 1, 71322),
    ("redoubtable", 1, 74521),
    ("refractory", 1, 65992),
    ("refulgent", 1, 93846),
    ("relegate", 1, 56257),
    ("remonstrate", 1, 49647),
    ("reprobate", 1, 72853),
    ("repudiate", 1, 66867),
    ("sagacious", 1, 68514),
    ("salubrious", 1, 73480),
    ("sangfroid", 1, 49391),
    ("satiate", 1, 46398),
    ("sedulous", 1, 92194),
    ("serendipity", 1, 51902),
    ("sesquipedalian", 1, 99005),
    ("somnolent", 1, 44960),
    ("sophistry", 1, 73679),
    ("soporific", 1, 70259),
    ("specious", 1, 45824),
    ("stymie", 1, 54338),
    ("subjugate", 1, 51513),
    ("supplant", 1, 54586),
    ("surfeit", 1, 72817),
    ("sycophant", 1, 57820),
    ("tangential", 1, 77073),
    ("timorous", 1, 78170),
    ("torpid", 1, 45051),
    ("tractable", 1, 59837),
    ("trenchant", 1, 58752),
    ("truculent", 1, 73107),
    ("ululate", 1, 59079),
    ("umbrage", 1, 64401),
    ("unctuous", 1, 58508),
    ("underlie", 1, 74260),
    ("upbraid", 1, 59072),
    ("vacillate", 1, 52206),
    ("variegated", 1, 45701),
    ("venerate", 1, 76403),
    ("verbose", 1, 45759),
    ("vestige", 1, 64146),
    ("vilify", 1, 50582),
    ("vindicate", 1, 64114),
    ("vitiate", 1, 53627),
    ("vociferous", 1, 71268),
    ("voluble", 1, 57348),
    ("winsome", 1, 43950),
    ("xenophobia", 1, 76471),
    ("zealot", 1, 60529),
    ("zeitgeist", 1, 59724),
    ("zephyr", 1, 51530),
    // Difficulty 2 (Advanced CEFR C1 Academic & Literary)
    ("aberration", 2, 10914),
    ("abhor", 2, 40675),
    ("acquiesce", 2, 19129),
    ("admonish", 2, 16197),
    ("alacrity", 2, 3846),
    ("amid", 2, 4814),
    ("antipathy", 2, 39281),
    ("antithesis", 2, 30589),
    ("apathy", 2, 38020),
    ("arcane", 2, 20376),
    ("archaic", 2, 35794),
    ("arduous", 2, 13141),
    ("ascetic", 2, 19537),
    ("astonish", 2, 41837),
    ("audacious", 2, 16205),
    ("automaton", 2, 35511),
    ("avarice", 2, 20190),
    ("brevity", 2, 34112),
    ("cajole", 2, 20417),
    ("capricious", 2, 36842),
    ("caustic", 2, 39615),
    ("censure", 2, 26343),
    ("circumspect", 2, 24001),
    ("clandestine", 2, 42181),
    ("conciliatory", 2, 23664),
    ("concur", 2, 26594),
    ("condone", 2, 21201),
    ("connoisseur", 2, 9018),
    ("contentious", 2, 4534),
    ("conundrum", 2, 38883),
    ("copious", 2, 19549),
    ("corroborate", 2, 8030),
    ("culpable", 2, 38005),
    ("cumbersome", 2, 35131),
    ("dearth", 2, 39461),
    ("decorum", 2, 15057),
    ("deferential", 2, 105264),
    ("desultory", 2, 22437),
    ("diatribe", 2, 11204),
    ("diffident", 2, 17523),
    ("disconsolate", 2, 16687),
    ("discordant", 2, 18327),
    ("discrepancy", 2, 31709),
    ("dispassionate", 2, 1271),
    ("divergent", 2, 105127),
    ("duplicity", 2, 7595),
    ("eclectic", 2, 28943),
    ("efficacy", 2, 37057),
    ("effrontery", 2, 24292),
    ("elicit", 2, 39242),
    ("embellish", 2, 19030),
    ("emulate", 2, 31446),
    ("endocrine", 2, 79933),
    ("enigma", 2, 11524),
    ("ephemeral", 2, 3367),
    ("epiphany", 2, 13505),
    ("epitome", 2, 22340),
    ("equanimity", 2, 39967),
    ("eradicate", 2, 35729),
    ("esoteric", 2, 22280),
    ("eulogy", 2, 5636),
    ("euphemism", 2, 2964),
    ("exemplary", 2, 42821),
    ("fastidious", 2, 26919),
    ("flagrant", 2, 27627),
    ("fledgling", 2, 349),
    ("flippant", 2, 38386),
    ("forestall", 2, 12985),
    ("fortuitous", 2, 11812),
    ("fractious", 2, 8691),
    ("frugal", 2, 20383),
    ("gargantuan", 2, 28487),
    ("garrulous", 2, 13003),
    ("glib", 2, 25179),
    ("grandiose", 2, 22088),
    ("gratuitous", 2, 32766),
    ("gregarious", 2, 34693),
    ("grievous", 2, 30076),
    ("guile", 2, 6178),
    ("hapless", 2, 20878),
    ("harangue", 2, 27115),
    ("hector", 2, 42888),
    ("heretic", 2, 2413),
    ("hiatus", 2, 37727),
    ("hubris", 2, 36926),
    ("ignominious", 2, 21965),
    ("immutable", 2, 36199),
    ("imperious", 2, 7754),
    ("impervious", 2, 5709),
    ("impetuous", 2, 30255),
    ("implacable", 2, 39830),
    ("impudent", 2, 24876),
    ("inane", 2, 6741),
    ("incipient", 2, 3502),
    ("incongruous", 2, 22752),
    ("indolent", 2, 42267),
    ("indomitable", 2, 19813),
    ("ineffable", 2, 9639),
    ("inscrutable", 2, 16699),
    ("insipid", 2, 43177),
    ("insolent", 2, 16107),
    ("insular", 2, 16737),
    ("intractable", 2, 4283),
    ("intrepid", 2, 34183),
    ("inured", 2, 102358),
    ("invective", 2, 9559),
    ("inveterate", 2, 29913),
    ("irascible", 2, 5608),
    ("itinerant", 2, 15922),
    ("judicious", 2, 23932),
    ("laconic", 2, 35248),
    ("largesse", 2, 33995),
    ("levity", 2, 32584),
    ("limpid", 2, 6982),
    ("magnanimous", 2, 28211),
    ("malleable", 2, 43137),
    ("mercurial", 2, 31413),
    ("mitigate", 2, 16026),
    ("mollify", 2, 5381),
    ("morose", 2, 43063),
    ("nebulous", 2, 69276),
    ("nefarious", 2, 53794),
    ("obsequious", 2, 73019),
    ("obstinate", 2, 61214),
    ("obtuse", 2, 48468),
    ("onerous", 2, 59661),
    ("opulent", 2, 69290),
    ("ostentatious", 2, 75340),
    ("paragon", 2, 44503),
    ("pariah", 2, 68546),
    ("pedantic", 2, 104833),
    ("perfunctory", 2, 78270),
    ("pernicious", 2, 77133),
    ("peruse", 2, 62177),
    ("placate", 2, 71732),
    ("plethora", 2, 58728),
    ("poignant", 2, 59985),
    ("precocious", 2, 77456),
    ("predilection", 2, 69679),
    ("presumptuous", 2, 56003),
    ("prodigal", 2, 53553),
    ("prodigious", 2, 74954),
    ("querulous", 2, 68210),
    ("quiescent", 2, 74980),
    ("rancor", 2, 56812),
    ("rapacious", 2, 58149),
    ("recalcitrant", 2, 46132),
    ("reprehensible", 2, 75851),
    ("rescind", 2, 74338),
    ("ribald", 2, 54218),
    ("rife", 2, 64918),
    ("rudimentary", 2, 59106),
    ("salient", 2, 65234),
    ("sanctimonious", 2, 52462),
    ("sanguine", 2, 55160),
    ("scintillating", 2, 68937),
    ("scrupulous", 2, 67819),
    ("sinuous", 2, 57917),
    ("solicitous", 2, 46448),
    ("sonorous", 2, 66600),
    ("spurious", 2, 53788),
    ("squalid", 2, 61215),
    ("staid", 2, 60310),
    ("strident", 2, 56393),
    ("sublime", 2, 65901),
    ("subservient", 2, 62644),
    ("subversive", 2, 64806),
    ("succinct", 2, 51989),
    ("supercilious", 2, 71294),
    ("superfluous", 2, 53511),
    ("surreptitious", 2, 73110),
    ("tacit", 2, 50744),
    ("taciturn", 2, 44246),
    ("tawdry", 2, 70208),
    ("temerity", 2, 72052),
    ("tenacious", 2, 48674),
    ("transient", 2, 77922),
    ("turgid", 2, 62331),
    ("ubiquitous", 2, 52437),
    ("unequivocal", 2, 70727),
    ("unfettered", 2, 46626),
    ("untoward", 2, 49055),
    ("urbane", 2, 46904),
    ("usurp", 2, 45337),
    ("vacuous", 2, 69836),
    ("vapid", 2, 64511),
    ("vehement", 2, 49089),
    ("veracity", 2, 60108),
    ("verdant", 2, 69740),
    ("vexation", 2, 57106),
    ("vicarious", 2, 70338),
    ("virulent", 2, 51186),
    ("viscous", 2, 46584),
    ("voracious", 2, 73677),
    ("wane", 2, 69830),
    ("wizened", 2, 53455),
    ("yoke", 2, 45411),
    ("zenith", 2, 76245),
    // Difficulty 3 (Upper-Intermediate CEFR B2/C1 - Balanced baseline)
    ("ambiguous", 3, 24295),
    ("ambivalent", 3, 17619),
    ("arbitrary", 3, 11315),
    ("benevolent", 3, 30789),
    ("catalyst", 3, 31830),
    ("coincide", 3, 16172),
    ("commence", 3, 6996),
    ("compel", 3, 1286),
    ("conform", 3, 12674),
    ("consequent", 3, 19262),
    ("contemplate", 3, 4756),
    ("deficient", 3, 35031),
    ("depict", 3, 5010),
    ("deviate", 3, 6812),
    ("devise", 3, 151),
    ("disclose", 3, 26233),
    ("distort", 3, 39473),
    ("eminent", 3, 27254),
    ("esteemed", 3, 82075),
    ("exhaustive", 3, 28933),
    ("expedient", 3, 29320),
    ("extraneous", 3, 7373),
    ("facetious", 3, 23762),
    ("feasible", 3, 4278),
    ("impartial", 3, 30009),
    ("implicit", 3, 9022),
    ("inadvertent", 3, 17579),
    ("indigenous", 3, 5574),
    ("inept", 3, 31343),
    ("inert", 3, 15858),
    ("infer", 3, 24708),
    ("inhibit", 3, 2221),
    ("invoke", 3, 34839),
    ("lament", 3, 23604),
    ("latent", 3, 13423),
    ("lethargic", 3, 541),
    ("negligent", 3, 72001),
    ("nocturnal", 3, 57714),
    ("noxious", 3, 56506),
    ("obsolete", 3, 77545),
    ("partisan", 3, 69248),
    ("pervasive", 3, 43456),
    ("pragmatic", 3, 48523),
    ("preclude", 3, 52069),
    ("predominant", 3, 49212),
    ("profuse", 3, 62884),
    ("prolific", 3, 51942),
    ("propensity", 3, 55829),
    ("prosaic", 3, 51586),
    ("prosper", 3, 74179),
    ("provincial", 3, 55104),
    ("quandary", 3, 63103),
    ("refine", 3, 60619),
    ("reiterate", 3, 47445),
    ("renounce", 3, 78262),
    ("resilient", 3, 57399),
    ("reticent", 3, 60499),
    ("revere", 3, 59578),
    ("scarcely", 3, 55533),
    ("scrutinize", 3, 55161),
    ("servile", 3, 58840),
    ("substantiate", 3, 77572),
    // Difficulty 4 (Intermediate CEFR B2 Vocabulary)
    ("abundant", 4, 6756),
    ("adequate", 4, 6120),
    ("aesthetic", 4, 36175),
    ("alleviate", 4, 8055),
    ("anticipate", 4, 8729),
    ("apparent", 4, 14117),
    ("appease", 4, 40934),
    ("articulate", 4, 25737),
    ("assert", 4, 14264),
    ("attain", 4, 10391),
    ("austere", 4, 4121),
    ("authentic", 4, 12623),
    ("belligerent", 4, 23239),
    ("benign", 4, 14432),
    ("cacophony", 4, 9795),
    ("coherent", 4, 41136),
    ("complacent", 4, 34186),
    ("comprehensive", 4, 41506),
    ("conspicuous", 4, 36650),
    ("contradict", 4, 22113),
    ("crucial", 4, 751),
    ("cursory", 4, 19788),
    ("deliberate", 4, 21843),
    ("diminish", 4, 18524),
    ("discern", 4, 29273),
    ("discreet", 4, 28641),
    ("disdain", 4, 16744),
    ("diverse", 4, 42936),
    ("elaborate", 4, 18417),
    ("eloquent", 4, 39084),
    ("elusive", 4, 31846),
    ("empathy", 4, 20840),
    ("empirical", 4, 30481),
    ("enhance", 4, 22868),
    ("evident", 4, 43103),
    ("exclusive", 4, 40687),
    ("explicit", 4, 12638),
    ("extravagant", 4, 21949),
    ("facilitate", 4, 36452),
    ("fervent", 4, 14071),
    ("flourish", 4, 9688),
    ("formidable", 4, 37678),
    ("foster", 4, 25818),
    ("furtive", 4, 1620),
    ("futile", 4, 2315),
    ("haughty", 4, 35004),
    ("hierarchy", 4, 27762),
    ("illicit", 4, 42541),
    ("imminent", 4, 38515),
    ("impassive", 4, 21320),
    ("impose", 4, 945),
    ("indifferent", 4, 13635),
    ("induce", 4, 31464),
    ("inevitable", 4, 6734),
    ("infamous", 4, 6157),
    ("inherent", 4, 6449),
    ("innocuous", 4, 34733),
    ("insight", 4, 43044),
    ("integrate", 4, 32170),
    ("intervene", 4, 30168),
    ("intricate", 4, 19991),
    ("languid", 4, 35122),
    ("lucid", 4, 18071),
    ("luminous", 4, 7494),
    ("malevolent", 4, 25080),
    ("manifest", 4, 17957),
    ("melancholy", 4, 21478),
    ("meticulous", 4, 3115),
    ("mundane", 4, 3770),
    ("myriad", 4, 4735),
    ("nonchalant", 4, 45910),
    ("nostalgia", 4, 77740),
    ("notable", 4, 49850),
    ("oblivious", 4, 54014),
    ("obscure", 4, 48688),
    ("obtain", 4, 47023),
    ("ominous", 4, 67981),
    ("opaque", 4, 54363),
    ("paradigm", 4, 66242),
    ("penchant", 4, 51197),
    ("perceive", 4, 51768),
    ("petulant", 4, 60286),
    ("plausible", 4, 70711),
    ("ponder", 4, 58435),
    ("precarious", 4, 57143),
    ("precede", 4, 59713),
    ("precise", 4, 60389),
    ("prevail", 4, 73663),
    ("profound", 4, 54502),
    ("prominent", 4, 47249),
    ("propriety", 4, 62890),
    ("pungent", 4, 44935),
    ("quell", 4, 57221),
    ("raucous", 4, 64536),
    ("rebuke", 4, 67582),
    ("reluctant", 4, 55426),
    ("rigid", 4, 47949),
    ("robust", 4, 63202),
    ("ruinous", 4, 69462),
    ("skepticism", 4, 51891),
    ("stoic", 4, 72645),
    ("subsequent", 4, 65215),
    ("subtle", 4, 48265),
    ("suppress", 4, 45490),
    ("sustain", 4, 49113),
    ("tedious", 4, 50093),
    ("tentative", 4, 59946),
    ("tenuous", 4, 49946),
    ("trepidation", 4, 64538),
    ("unprecedented", 4, 63111),
    ("wan", 4, 61771),
    ("wanton", 4, 65555),
    ("wistful", 4, 65423),
    // Difficulty 5 (Foundational Academic Vocabulary - shown on highest slider 'More Hints')
    ("cease", 5, 2688),
    ("click", 5, 42952),
    ("conceal", 5, 31359),
    ("consent", 5, 12349),
    ("daunting", 5, 37877),
    ("deceive", 5, 3431),
    ("derive", 5, 12563),
    ("deter", 5, 6440),
    ("docile", 5, 13436),
    ("dormant", 5, 6990),
    ("download", 5, 28861),
    ("dubious", 5, 18148),
    ("endure", 5, 1197),
    ("genuine", 5, 21375),
    ("hesitate", 5, 5308),
    ("hostile", 5, 14994),
    ("housewife", 5, 7958),
    ("immense", 5, 7997),
    ("incapable", 5, 37554),
    ("intense", 5, 22987),
    ("lever", 5, 4712),
    ("mansion", 5, 9074),
    ("persist", 5, 61561),
    ("provoke", 5, 69473),
    ("prudent", 5, 53379),
    ("pursue", 5, 68585),
    ("rational", 5, 54323),
    ("resemble", 5, 48774),
    ("restrain", 5, 62551),
    ("rhetoric", 5, 72759),
    ("shiver", 5, 65814),
    ("sincere", 5, 52396),
    ("solitary", 5, 50799),
    ("splendid", 5, 54385),
    ("tolerate", 5, 63145),
    ("trigger", 5, 60422),
    ("undermine", 5, 63315),
    ("utilize", 5, 53528),
    ("valid", 5, 55287),
    ("vanish", 5, 50145),
    ("vital", 5, 46110),
    ("vivid", 5, 45015),
    ("volatile", 5, 62706),
    ("wry", 5, 51965),
];

static WORDWISE_DICT_BYTES: &[u8] = include_bytes!("wordwise_dict.bin");

static STOPWORDS_SET: OnceLock<HashSet<&'static str>> = OnceLock::new();
static COMMON_LEMMAS_SET: OnceLock<HashSet<&'static str>> = OnceLock::new();
static ACRONYMS_SET: OnceLock<HashSet<&'static str>> = OnceLock::new();
static VOCAB_MAP: OnceLock<HashMap<&'static str, (u8, u32)>> = OnceLock::new();

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StemOutcome {
    Found((u8, u32)),
    CommonStop,
    Miss,
}

fn is_all_upper(s: &str) -> bool {
    let mut has_alpha = false;
    for c in s.chars() {
        if c.is_alphabetic() {
            has_alpha = true;
            if !c.is_ascii_uppercase() {
                return false;
            }
        }
    }
    has_alpha
}

fn is_title_case(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    first.is_uppercase() && chars.any(|c| c.is_lowercase())
}

fn is_plural_all_upper(s: &str) -> bool {
    let Some(prefix) = s.strip_suffix('s') else {
        return false;
    };
    prefix.chars().filter(|c| c.is_ascii_uppercase()).count() >= 2 && is_all_upper(prefix)
}

fn is_ascii_vowel(b: u8) -> bool {
    matches!(b, b'a' | b'e' | b'i' | b'o' | b'u')
}

/// Returns `true` when `s` ends in a single ASCII vowel (`a,e,i,o,u`) followed by
/// a single ASCII consonant excluding `w, x, y` (preceded by a non-vowel or start of string).
fn ends_in_single_vowel_consonant(s: &str) -> bool {
    let bytes = s.as_bytes();
    let len = bytes.len();
    if len < 2 {
        return false;
    }
    let last = bytes[len - 1];
    let prev = bytes[len - 2];
    if !last.is_ascii_alphabetic() || is_ascii_vowel(last) || matches!(last, b'w' | b'x' | b'y') {
        return false;
    }
    if !is_ascii_vowel(prev) {
        return false;
    }
    len == 2 || !is_ascii_vowel(bytes[len - 3])
}

/// Parses a `WWK1` binary dataset slice into a map of `lemma -> (difficulty, sense_id)`.
fn parse_wwk1_entries_from_bytes(bytes: &[u8]) -> HashMap<&str, (u8, u32)> {
    if bytes.len() < 8 || &bytes[0..4] != b"WWK1" {
        return HashMap::new();
    }
    let Some(count_bytes) = bytes.get(4..8).and_then(|s| s.try_into().ok()) else {
        return HashMap::new();
    };
    let count = u32::from_le_bytes(count_bytes) as usize;
    let max_possible = (bytes.len() - 8) / 6;
    let mut map = HashMap::with_capacity(count.min(max_possible));

    let mut offset = 8;
    for _ in 0..count {
        if offset >= bytes.len() {
            break;
        }
        let len = bytes[offset] as usize;
        offset += 1;
        if bytes.len() - offset < len + 5 {
            break;
        }
        if let Ok(lemma) = std::str::from_utf8(&bytes[offset..offset + len]) {
            offset += len;
            let diff = bytes[offset];
            offset += 1;
            if let Some(sense_bytes) = bytes
                .get(offset..offset + 4)
                .and_then(|s| s.try_into().ok())
            {
                let sense_id = u32::from_le_bytes(sense_bytes);
                offset += 4;
                map.entry(lemma).or_insert((diff, sense_id));
            } else {
                break;
            }
        } else {
            offset += len + 5;
        }
    }
    map
}

/// Parses the embedded `WWK1` binary dataset into a map of `lemma -> (difficulty, sense_id)`.
fn parse_wwk1_entries() -> HashMap<&'static str, (u8, u32)> {
    parse_wwk1_entries_from_bytes(WORDWISE_DICT_BYTES)
}

fn parse_builtin_and_ground_truth_vocab() -> HashMap<&'static str, (u8, u32)> {
    let mut map = parse_wwk1_entries();

    // Apply curated baseline difficulty overrides on top of WWK1 entries
    for &(w, d, s) in BUILTIN_VOCABULARY {
        map.insert(w, (d, s));
    }

    map
}

pub struct LemmaDictionary;

impl LemmaDictionary {
    pub fn new() -> Self {
        STOPWORDS_SET.get_or_init(|| ENGLISH_STOPWORDS.iter().copied().collect());
        COMMON_LEMMAS_SET.get_or_init(|| COMMON_ENGLISH_LEMMAS.iter().copied().collect());
        ACRONYMS_SET.get_or_init(|| CASE_SENSITIVE_ACRONYMS.iter().copied().collect());
        VOCAB_MAP.get_or_init(parse_builtin_and_ground_truth_vocab);
        Self
    }

    /// Returns the total number of distinct lemmas loaded in the dictionary.
    pub fn len(&self) -> usize {
        let vocab = VOCAB_MAP.get_or_init(parse_builtin_and_ground_truth_vocab);
        vocab.len()
    }

    /// Returns whether the dictionary contains no entries.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Looks up a word candidate with sentence-position context.
    ///
    /// - Enforces all-uppercase matching for ambiguous acronyms (`CASE_SENSITIVE_ACRONYMS`).
    /// - Suppresses mid-sentence Title-Case proper nouns (`!at_sentence_start && is_title_case`).
    /// - Never lets `COMMON_ENGLISH_LEMMAS` mask entries present in `VOCAB_MAP`.
    /// - Applies suffix-specific English orthography stemming rules with `CommonStop` short-circuiting.
    pub fn lookup_with_context(
        &self,
        word: &str,
        min_word_len: usize,
        at_sentence_start: bool,
    ) -> Option<(u8, u32)> {
        let stopwords = STOPWORDS_SET.get_or_init(|| ENGLISH_STOPWORDS.iter().copied().collect());
        let common_lemmas =
            COMMON_LEMMAS_SET.get_or_init(|| COMMON_ENGLISH_LEMMAS.iter().copied().collect());
        let acronyms =
            ACRONYMS_SET.get_or_init(|| CASE_SENSITIVE_ACRONYMS.iter().copied().collect());
        let vocab = VOCAB_MAP.get_or_init(parse_builtin_and_ground_truth_vocab);

        let raw_trimmed = word.trim().trim_matches(
            &[
                '\'', '’', '"', '“', '”', '`', ',', '.', ';', ':', '!', '?', '-',
            ][..],
        );
        let raw_base = raw_trimmed
            .strip_suffix("'s")
            .or_else(|| raw_trimmed.strip_suffix("’s"))
            .or_else(|| raw_trimmed.strip_suffix("'S"))
            .or_else(|| raw_trimmed.strip_suffix("’S"))
            .unwrap_or(raw_trimmed);

        let is_upper = is_all_upper(raw_base);
        let plural_upper = is_plural_all_upper(raw_base);
        let title_case = is_title_case(raw_base);

        let mut clean = raw_base.to_lowercase();
        if clean.contains('’') {
            clean = clean.replace('’', "'");
        }

        if clean.len() < min_word_len || stopwords.contains(clean.as_str()) {
            return None;
        }

        if acronyms.contains(clean.as_str()) && !is_upper {
            return None;
        }

        if !at_sentence_start && title_case && !plural_upper {
            return None;
        }

        // Direct lookup (VOCAB_MAP always takes precedence over COMMON_ENGLISH_LEMMAS)
        if let Some(&res) = vocab.get(clean.as_str()) {
            return Some(res);
        }
        if common_lemmas.contains(clean.as_str()) {
            return None;
        }

        let probe_stem = |s: &str| -> StemOutcome {
            if acronyms.contains(s) && !(is_upper || plural_upper) {
                return StemOutcome::CommonStop;
            }
            if s.len() >= min_word_len
                && let Some(&res) = vocab.get(s)
            {
                return StemOutcome::Found(res);
            }
            if common_lemmas.contains(s) || stopwords.contains(s) {
                return StemOutcome::CommonStop;
            }
            StemOutcome::Miss
        };

        // 1. -ies -> -ie (e.g. "cookies" -> "cookie") before -y (e.g. "cities" -> "city")
        if let Some(stem) = clean.strip_suffix("ies")
            && stem.len() >= 2
        {
            let with_ie = format!("{stem}ie");
            match probe_stem(&with_ie) {
                StemOutcome::Found(res) => return Some(res),
                StemOutcome::CommonStop => return None,
                StemOutcome::Miss => {}
            }
            let with_y = format!("{stem}y");
            match probe_stem(&with_y) {
                StemOutcome::Found(res) => return Some(res),
                StemOutcome::CommonStop => return None,
                StemOutcome::Miss => {}
            }
        }

        // 2. -es (sibilant / -o vs non-sibilant +e / single -s) and bare -s
        if let Some(stem) = clean.strip_suffix("es") {
            let is_sibilant_or_o = stem.ends_with("ss")
                || stem.ends_with("sh")
                || stem.ends_with("ch")
                || stem.ends_with('x')
                || stem.ends_with('z')
                || stem.ends_with('o');
            if is_sibilant_or_o {
                match probe_stem(stem) {
                    StemOutcome::Found(res) => return Some(res),
                    StemOutcome::CommonStop => return None,
                    StemOutcome::Miss => {}
                }
                let with_e = format!("{stem}e");
                return match probe_stem(&with_e) {
                    StemOutcome::Found(res) => Some(res),
                    StemOutcome::CommonStop | StemOutcome::Miss => None,
                };
            }
            let with_e = format!("{stem}e");
            match probe_stem(&with_e) {
                StemOutcome::Found(res) => return Some(res),
                StemOutcome::CommonStop => return None,
                StemOutcome::Miss => {}
            }
            if stem.ends_with('s') {
                return match probe_stem(stem) {
                    StemOutcome::Found(res) => Some(res),
                    StemOutcome::CommonStop | StemOutcome::Miss => None,
                };
            }
            return None;
        } else if !clean.ends_with("ss")
            && let Some(stem) = clean.strip_suffix('s')
        {
            return match probe_stem(stem) {
                StemOutcome::Found(res) => Some(res),
                StemOutcome::CommonStop | StemOutcome::Miss => None,
            };
        }

        // 3. -ied -> -y
        if let Some(stem) = clean.strip_suffix("ied")
            && stem.len() >= 2
        {
            let with_y = format!("{stem}y");
            match probe_stem(&with_y) {
                StemOutcome::Found(res) => return Some(res),
                StemOutcome::CommonStop => return None,
                StemOutcome::Miss => {}
            }
        }

        // 4. -ed and -ing
        for (suffix, is_ing) in [("ed", false), ("ing", true)] {
            if let Some(stem) = clean.strip_suffix(suffix) {
                // (a) -ying -> -ie ("lying" -> "lie")
                if is_ing
                    && let Some(y_base) = stem.strip_suffix('y')
                    && !y_base.is_empty()
                {
                    let with_ie = format!("{y_base}ie");
                    match probe_stem(&with_ie) {
                        StemOutcome::Found(res) => return Some(res),
                        StemOutcome::CommonStop => return None,
                        StemOutcome::Miss => {}
                    }
                }

                // (b) -cked / -cking -> -c (only after probing full -ck stem)
                if stem.ends_with("ck") {
                    match probe_stem(stem) {
                        StemOutcome::Found(res) => return Some(res),
                        StemOutcome::CommonStop => return None,
                        StemOutcome::Miss => {}
                    }
                    if stem.len() >= 4
                        && let Some(c_stem) = stem.strip_suffix('k')
                    {
                        match probe_stem(c_stem) {
                            StemOutcome::Found(res) => return Some(res),
                            StemOutcome::CommonStop => return None,
                            StemOutcome::Miss => {}
                        }
                    }
                }

                // (c) Doubled-consonant check: stop on common doubled lemmas ("telling" -> "tell")
                // and preserve natural double-letter lemmas ("culled" -> "cull", "polled" -> "poll")
                // before undoubling CVC-doubled verbs ("compelled" -> "compel", "setting" -> "set").
                let bytes = stem.as_bytes();
                if bytes.len() > 2 {
                    let last = bytes[bytes.len() - 1];
                    if last.is_ascii_alphabetic() && last == bytes[bytes.len() - 2] {
                        if common_lemmas.contains(stem) || stopwords.contains(stem) {
                            return None;
                        }
                        if matches!(last, b'l' | b's' | b'f' | b'z')
                            && stem.len() >= min_word_len
                            && let Some(&res) = vocab.get(stem)
                        {
                            return Some(res);
                        }
                        let single = &stem[..bytes.len() - 1];
                        match probe_stem(single) {
                            StemOutcome::Found(res) => return Some(res),
                            StemOutcome::CommonStop => return None,
                            StemOutcome::Miss => {}
                        }
                    }
                }

                // (d) Bare stem vs +e ordering with English CVC orthography guard
                if ends_in_single_vowel_consonant(stem) {
                    let with_e = format!("{stem}e");
                    match probe_stem(&with_e) {
                        StemOutcome::Found(res) => return Some(res),
                        StemOutcome::CommonStop => return None,
                        StemOutcome::Miss => {}
                    }
                    if stem.len() >= 4 {
                        match probe_stem(stem) {
                            StemOutcome::Found(res) => return Some(res),
                            StemOutcome::CommonStop => return None,
                            StemOutcome::Miss => {}
                        }
                    }
                } else {
                    if stem.len() >= 3 && (common_lemmas.contains(stem) || stopwords.contains(stem))
                    {
                        return None;
                    }
                    let bytes = stem.as_bytes();
                    let is_3letter_wxy =
                        bytes.len() == 3 && stem.ends_with(['w', 'x', 'y']) && bytes[1] != bytes[2];
                    let is_vcc_doubled = bytes.len() == 3
                        && is_ascii_vowel(bytes[0])
                        && !is_ascii_vowel(bytes[1])
                        && bytes[1].is_ascii_alphabetic()
                        && bytes[1] == bytes[2];
                    if stem.len() >= 4 || is_3letter_wxy || is_vcc_doubled {
                        match probe_stem(stem) {
                            StemOutcome::Found(res) => return Some(res),
                            StemOutcome::CommonStop => return None,
                            StemOutcome::Miss => {}
                        }
                    }
                    let with_e = format!("{stem}e");
                    match probe_stem(&with_e) {
                        StemOutcome::Found(res) => return Some(res),
                        StemOutcome::CommonStop => return None,
                        StemOutcome::Miss => {}
                    }
                }
            }
        }

        // 5. -ily -> -y
        if let Some(stem) = clean.strip_suffix("ily")
            && stem.len() >= 2
        {
            let with_y = format!("{stem}y");
            match probe_stem(&with_y) {
                StemOutcome::Found(res) => return Some(res),
                StemOutcome::CommonStop => return None,
                StemOutcome::Miss => {}
            }
        } else if let Some(stem) = clean.strip_suffix("ly")
            && stem.len() >= 4
        {
            // 6. Separate -ly (NO undoubling and NO generic +e)
            return match probe_stem(stem) {
                StemOutcome::Found(res) => Some(res),
                StemOutcome::CommonStop | StemOutcome::Miss => None,
            };
        }

        // 7. -ier / -iest -> -y
        for suffix in ["ier", "iest"] {
            if let Some(stem) = clean.strip_suffix(suffix)
                && stem.len() >= 2
            {
                let with_y = format!("{stem}y");
                match probe_stem(&with_y) {
                    StemOutcome::Found(res) => return Some(res),
                    StemOutcome::CommonStop => return None,
                    StemOutcome::Miss => {}
                }
            }
        }

        None
    }

    /// Looks up a word candidate in the dictionary assuming sentence-initial context.
    /// Normalizes punctuation and attempts standard English suffix stemming.
    pub fn lookup(&self, word: &str, min_word_len: usize) -> Option<(u8, u32)> {
        self.lookup_with_context(word, min_word_len, true)
    }
}

impl Default for LemmaDictionary {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_lemma_dictionary_lookups() {
        let dict = LemmaDictionary::new();

        // 1. Direct hit (Difficulty 1 GRE / CEFR C2)
        let res = dict.lookup("ameliorate", 3);
        assert_eq!(res, Some((1, 35386)));

        // 2. Inflected form in master lexicon
        let res2 = dict.lookup("ameliorating", 3);
        assert_eq!(res2, Some((1, 97036)));

        // 3. Stopword filtered (including curly apostrophe normalization)
        assert_eq!(dict.lookup("the", 3), None);
        assert_eq!(dict.lookup("because", 3), None);
        assert_eq!(dict.lookup("don't", 3), None);
        assert_eq!(dict.lookup("don’t", 3), None);
        assert_eq!(dict.lookup("wasn’t", 3), None);
        assert_eq!(dict.lookup("--the--", 3), None);

        // 4. Short word filtered
        assert_eq!(dict.lookup("it", 3), None);

        // 5. Doubled consonant
        let res3 = dict.lookup("compelled", 3);
        assert_eq!(res3, Some((3, 1286)));

        // 6. Smart apostrophe (UTF-8 3-byte curly quote) - must not panic
        let res4 = dict.lookup("ameliorate’s", 3);
        assert_eq!(res4, Some((1, 35386)));
        let res5 = dict.lookup("ameliorate's", 3);
        assert_eq!(res5, Some((1, 35386)));

        // 7. Verify curated difficulty calibrations for jaundiced, housewife, and endocrine
        assert_eq!(dict.lookup("jaundiced", 3), Some((1, 19346)));
        assert_eq!(dict.lookup("jaundice", 3), Some((1, 1306)));
        assert_eq!(dict.lookup("housewife", 3), Some((5, 7958)));
        assert_eq!(dict.lookup("endocrine", 3), Some((2, 79933)));

        // 8. English orthography guard against spurious 3-letter suffix stripping
        // e.g. "lived" must NOT stem to Roman numeral "liv", "faded" to "fad", "hoped" to "hop"
        assert_eq!(dict.lookup("lived", 3), None);
        assert_eq!(dict.lookup("Lived", 3), None);
        assert_eq!(dict.lookup("faded", 3), None);
        assert_eq!(dict.lookup("hoped", 3), None);
        assert_eq!(dict.lookup("cared", 3), None);
    }

    #[test]
    fn test_ground_truth_vocabulary_scale_and_difficulties() {
        let dict = LemmaDictionary::new();

        // Ensure 50,000+ entries loaded
        assert!(
            dict.len() >= 50_000,
            "Expected at least 50,000 ground truth lemmas, got {}",
            dict.len()
        );
        assert!(!dict.is_empty());

        // Test scientific/biological coverage from expanded master dictionary
        let endo = dict.lookup("endocrine", 3);
        assert_eq!(endo, Some((2, 79933)));

        let endo_logy = dict.lookup("endocrinology", 3);
        assert_eq!(endo_logy, Some((2, 80436)));

        // Test lookups across all 5 difficulty levels from ground truth dataset
        let diff1 = dict.lookup("abstruse", 3);
        assert!(diff1.is_some());
        assert_eq!(diff1.unwrap().0, 1);

        let diff2 = dict.lookup("zenith", 3);
        assert!(diff2.is_some());
        assert_eq!(diff2.unwrap().0, 2);

        let diff3 = dict.lookup("plausibility", 3);
        assert!(diff3.is_some());
        assert_eq!(diff3.unwrap().0, 3);

        let diff4 = dict.lookup("unearth", 3);
        assert!(diff4.is_some());
        assert_eq!(diff4.unwrap().0, 4);

        let diff5 = dict.lookup("handbook", 3);
        assert!(diff5.is_some());
        assert_eq!(diff5.unwrap().0, 5);
    }

    #[test]
    fn test_lookup_multibyte_utf8_doubled_trailing_bytes_no_panic() {
        let dict = LemmaDictionary::new();

        // Multi-byte UTF-8 characters whose final two continuation bytes are identical
        // (e.g., '丸' = [0xE4, 0xB8, 0xB8], '充' = [0xE5, 0x85, 0x85], '興' = [0xE8, 0x88, 0x88],
        // '쀀' = [0xEC, 0x80, 0x80], 'ṹ' = [0xE1, 0xB9, 0xB9]) followed by English suffixes
        // previously triggered a char-boundary slice panic in doubled-consonant stemming.
        for candidate in [
            "丸s", "充s", "興ed", "쀀s", "ṹs", "丸ing", "丸ly", "丸es", "丸ed",
        ] {
            assert_eq!(
                dict.lookup(candidate, 3),
                None,
                "Expected None without panic for {:?}",
                candidate
            );
        }

        // Positive ASCII stemming must remain intact
        assert!(
            dict.lookup("compelled", 3).is_some(),
            "Doubled-consonant stemming for 'compelled' should return Some"
        );
        assert!(
            dict.lookup("hopped", 3).is_some(),
            "Doubled-consonant stemming for 'hopped' should return Some"
        );
        assert!(
            dict.lookup("ameliorating", 3).is_some(),
            "Lookup for 'ameliorating' should return Some"
        );
    }

    #[test]
    fn test_builtin_vocabulary_sense_ids_match_wordwise_dict_bin() {
        let wwk1 = parse_wwk1_entries();
        assert!(!wwk1.is_empty());

        for &(lemma, _diff, sense_id) in BUILTIN_VOCABULARY {
            let (_ww_diff, ww_sense_id) = wwk1.get(lemma).copied().unwrap_or_else(|| {
                panic!("BUILTIN_VOCABULARY entry {:?} missing from WWK1", lemma)
            });
            assert_eq!(
                sense_id, ww_sense_id,
                "BUILTIN_VOCABULARY sense_id mismatch for {:?}: expected {}, got {}",
                lemma, ww_sense_id, sense_id
            );
        }
    }

    #[test]
    fn test_parse_wwk1_entries_from_bytes_negative_and_boundary_cases() {
        let push_record = |buf: &mut Vec<u8>, lemma: &[u8], diff: u8, sense_id: u32| {
            buf.push(lemma.len() as u8);
            buf.extend_from_slice(lemma);
            buf.push(diff);
            buf.extend_from_slice(&sense_id.to_le_bytes());
        };

        // 1. Empty buffer and truncated header (< 8 bytes)
        assert!(parse_wwk1_entries_from_bytes(&[]).is_empty());
        assert!(parse_wwk1_entries_from_bytes(b"WWK1\x01\x00").is_empty());

        // 2. Wrong magic header
        let mut bad_magic = Vec::new();
        bad_magic.extend_from_slice(b"WWK2");
        bad_magic.extend_from_slice(&1u32.to_le_bytes());
        push_record(&mut bad_magic, b"alpha", 1, 100);
        assert!(parse_wwk1_entries_from_bytes(&bad_magic).is_empty());

        // 3. Declared count overflow (u32::MAX) with only 1 valid record
        let mut count_overflow = Vec::new();
        count_overflow.extend_from_slice(b"WWK1");
        count_overflow.extend_from_slice(&u32::MAX.to_le_bytes());
        push_record(&mut count_overflow, b"abstruse", 1, 8435);
        let parsed_overflow = parse_wwk1_entries_from_bytes(&count_overflow);
        assert_eq!(parsed_overflow.len(), 1);
        assert_eq!(parsed_overflow.get("abstruse"), Some(&(1, 8435)));

        // 4. Mid-entry truncated record (missing sense_id tail bytes) after valid record
        let mut truncated_rec = Vec::new();
        truncated_rec.extend_from_slice(b"WWK1");
        truncated_rec.extend_from_slice(&2u32.to_le_bytes());
        push_record(&mut truncated_rec, b"zenith", 2, 200);
        truncated_rec.push(5); // claims 5 lemma bytes + 5 tail bytes
        truncated_rec.extend_from_slice(b"trunc");
        truncated_rec.push(3);
        truncated_rec.extend_from_slice(&[0x01, 0x02]); // only 2 of 4 sense_id bytes
        let parsed_trunc = parse_wwk1_entries_from_bytes(&truncated_rec);
        assert_eq!(parsed_trunc.len(), 1);
        assert_eq!(parsed_trunc.get("zenith"), Some(&(2, 200)));

        // 5. Invalid UTF-8 lemma entry skipped while subsequent valid entry parses cleanly
        let mut bad_utf8 = Vec::new();
        bad_utf8.extend_from_slice(b"WWK1");
        bad_utf8.extend_from_slice(&2u32.to_le_bytes());
        push_record(&mut bad_utf8, &[0xFF, 0xFE, 0xFD], 1, 999);
        push_record(&mut bad_utf8, b"elucidate", 1, 36391);
        let parsed_utf8 = parse_wwk1_entries_from_bytes(&bad_utf8);
        assert_eq!(parsed_utf8.len(), 1);
        assert_eq!(parsed_utf8.get("elucidate"), Some(&(1, 36391)));

        // 6. Valid multi-entry roundtrip + duplicate lemma first-wins (or_insert)
        let mut multi = Vec::new();
        multi.extend_from_slice(b"WWK1");
        multi.extend_from_slice(&3u32.to_le_bytes());
        push_record(&mut multi, b"cogent", 1, 14904);
        push_record(&mut multi, b"cogent", 5, 99999); // duplicate must NOT overwrite first
        push_record(&mut multi, b"lucid", 3, 55555);
        let parsed_multi = parse_wwk1_entries_from_bytes(&multi);
        assert_eq!(parsed_multi.len(), 2);
        assert_eq!(parsed_multi.get("cogent"), Some(&(1, 14904)));
        assert_eq!(parsed_multi.get("lucid"), Some(&(3, 55555)));
    }

    #[test]
    fn test_s_suffix_never_tries_plus_e_stemming() {
        let dict = LemmaDictionary::new();
        let vocab = VOCAB_MAP.get_or_init(parse_builtin_and_ground_truth_vocab);

        // Bare -s plurals/verbs must NEVER try +e (e.g. "runs" != "rune", "hats" != "hate", "bits" != "bite", "cars" != "care")
        for (inflected, base, false_e) in [
            ("sons", "son", "sone"),
            ("pays", "pay", "paye"),
            ("runs", "run", "rune"),
            ("hats", "hat", "hate"),
            ("bits", "bit", "bite"),
            ("cars", "car", "care"),
        ] {
            if !vocab.contains_key(inflected) {
                assert_eq!(
                    dict.lookup(inflected, 3),
                    vocab.get(base).copied(),
                    "'{inflected}' must resolve only to '{base}', never '{false_e}'"
                );
                if vocab.contains_key(false_e) && !vocab.contains_key(base) {
                    assert_eq!(
                        dict.lookup(inflected, 3),
                        None,
                        "'{inflected}' must NOT match false +e lemma '{false_e}'"
                    );
                }
            }
        }

        // -es after sibilant checks bare stem first and NEVER falls through to -s (e.g. "passes" != "passe")
        for (inflected, base, false_s) in [
            ("passes", "pass", "passe"),
            ("crosses", "cross", "crosse"),
            ("boxes", "box", "boxe"),
        ] {
            if !vocab.contains_key(inflected) {
                assert_eq!(
                    dict.lookup(inflected, 3),
                    vocab.get(base).copied(),
                    "'{inflected}' must resolve to '{base}', never '{false_s}'"
                );
            }
        }

        // -ed/-ing doubled-consonant undoubling runs BEFORE +e ("stepped" -> "step", not "steppe")
        assert_eq!(
            dict.lookup("stepped", 3),
            vocab.get("stepped").or_else(|| vocab.get("step")).copied()
        );
        if vocab.contains_key("step") {
            assert_eq!(dict.lookup("stepped", 3), vocab.get("step").copied());
        }
        // "set" is a common word absent from VOCAB_MAP; "setting" must return None and never match "sett"
        assert_eq!(dict.lookup("setting", 3), None);
        assert_eq!(dict.lookup("compelled", 3), Some((3, 1286)));
        assert_eq!(
            dict.lookup("hopped", 3),
            vocab.get("hopped").or_else(|| vocab.get("hop")).copied()
        );

        // -ying -> -ie before +e ("lying" -> "lie", not "lye")
        assert_eq!(
            dict.lookup("lying", 3),
            vocab.get("lying").or_else(|| vocab.get("lie")).copied()
        );
        if vocab.contains_key("lie") {
            assert_eq!(dict.lookup("lying", 3), vocab.get("lie").copied());
        }

        // +e stemming still works for -ing/-ed ("ameliorating", "roped")
        assert_eq!(dict.lookup("ameliorating", 3), Some((1, 97036)));
        assert_eq!(
            dict.lookup("roped", 3),
            vocab.get("roped").or_else(|| vocab.get("rope")).copied()
        );
    }

    #[test]
    fn test_stemming_false_positives_blocked_by_common_lemmas_and_rules() {
        let dict = LemmaDictionary::new();
        let vocab = VOCAB_MAP.get_or_init(parse_builtin_and_ground_truth_vocab);

        assert_eq!(dict.lookup("married", 3), None); // never "marri"
        assert_eq!(dict.lookup("paying", 3), None); // never "paye"
        assert_eq!(dict.lookup("phones", 3), None); // never "phon"
        // "pole" IS in WWK1 (Diff 5); non-sibilant -es must resolve to "pole", never "pol" (Diff 2)
        assert_eq!(dict.lookup("poles", 3), vocab.get("pole").copied());
        assert_eq!(dict.lookup("crossed", 3), None); // never "crosse"
        assert_eq!(dict.lookup("setting", 3), None); // never "sett"
        assert_eq!(dict.lookup("pointed", 3), None); // never "pointe"
        assert_eq!(dict.lookup("putting", 3), None); // never "putt"
        assert_eq!(dict.lookup("finally", 3), None); // never "finale"
        assert_eq!(dict.lookup("supply", 3), None); // never "sup"
    }

    #[test]
    fn test_new_inflection_rules_ied_ily_cked_cking_ier_iest() {
        let dict = LemmaDictionary::new();
        let vocab = VOCAB_MAP.get_or_init(parse_builtin_and_ground_truth_vocab);

        // -ied -> -y
        assert_eq!(dict.lookup("embodied", 3), vocab.get("embodied").copied());
        assert_eq!(dict.lookup("envied", 3), vocab.get("envy").copied());
        assert_eq!(dict.lookup("pitied", 3), vocab.get("pity").copied());

        // -ily -> -y
        assert_eq!(dict.lookup("stealthily", 3), vocab.get("stealthy").copied());
        assert_eq!(dict.lookup("warily", 3), vocab.get("wary").copied());
        assert_eq!(dict.lookup("happily", 3), None);

        // -cked/-cking -> -c (never stripping -k off common -ck verbs like lacked/packed/picked)
        assert_eq!(dict.lookup("frolicked", 3), vocab.get("frolic").copied());
        assert_eq!(dict.lookup("frolicking", 3), vocab.get("frolic").copied());
        assert_eq!(dict.lookup("mimicked", 3), vocab.get("mimic").copied());
        assert_eq!(dict.lookup("picnicking", 3), vocab.get("picnic").copied());
        assert_eq!(dict.lookup("rocked", 3), None);
        assert_eq!(dict.lookup("lacked", 3), None); // never "lac"
        assert_eq!(dict.lookup("packed", 3), None); // never "pac"
        assert_eq!(dict.lookup("picked", 3), None); // never "pic"

        // -ier / -iest -> -y
        assert_eq!(dict.lookup("loftiest", 3), vocab.get("lofty").copied());
        assert_eq!(dict.lookup("pettiest", 3), vocab.get("petty").copied());
        assert_eq!(dict.lookup("easier", 3), None);
        assert_eq!(dict.lookup("happiest", 3), None);
    }

    #[test]
    fn test_vocab_map_not_masked_by_common_lemmas() {
        let dict = LemmaDictionary::new();
        let vocab = VOCAB_MAP.get_or_init(parse_builtin_and_ground_truth_vocab);

        assert_eq!(dict.lookup("abstruse", 3), Some((1, 8435)));
        assert_eq!(dict.lookup("ameliorate", 3), Some((1, 35386)));
        assert_eq!(dict.lookup("compel", 3), Some((3, 1286)));
        assert_eq!(dict.lookup("compelled", 3), Some((3, 1286)));
        assert_eq!(dict.lookup("hop", 3), vocab.get("hop").copied());
        assert_eq!(dict.lookup("hopped", 3), vocab.get("hop").copied());
        assert_eq!(dict.lookup("rope", 3), vocab.get("rope").copied());
        assert_eq!(dict.lookup("roped", 3), vocab.get("rope").copied());
        assert_eq!(dict.lookup("pole", 3), vocab.get("pole").copied());
        assert_eq!(dict.lookup("sack", 3), vocab.get("sack").copied());
        assert_eq!(dict.lookup("scarcely", 3), Some((3, 55533)));
        assert_eq!(dict.lookup("lying", 3), vocab.get("lie").copied());
    }

    #[test]
    fn test_case_sensitive_acronyms() {
        let dict = LemmaDictionary::new();
        let vocab = VOCAB_MAP.get_or_init(parse_builtin_and_ground_truth_vocab);

        assert_eq!(dict.lookup_with_context("led", 3, true), None);
        assert_eq!(dict.lookup_with_context("Led", 3, true), None);
        assert_eq!(dict.lookup_with_context("apr", 3, true), None);
        assert_eq!(dict.lookup_with_context("atm", 3, true), None);

        assert_eq!(
            dict.lookup_with_context("LED", 3, false),
            vocab.get("led").copied()
        );
        assert_eq!(
            dict.lookup_with_context("LED's", 3, false),
            vocab.get("led").copied()
        );
        assert_eq!(
            dict.lookup_with_context("APR", 3, false),
            vocab.get("apr").copied()
        );
        assert_eq!(
            dict.lookup_with_context("ATM", 3, false),
            vocab.get("atm").copied()
        );
    }

    #[test]
    fn test_proper_noun_mid_sentence_guard() {
        let dict = LemmaDictionary::new();
        let vocab = VOCAB_MAP.get_or_init(parse_builtin_and_ground_truth_vocab);

        for name in ["Grace", "Victor", "Frank", "Cliff", "Wade", "Grace's"] {
            assert_eq!(
                dict.lookup_with_context(name, 3, false),
                None,
                "Mid-sentence Title-Case proper noun {name:?} must be suppressed"
            );
        }

        // Lowercase common words and sentence-start capitalized tokens behave per dictionary
        assert_eq!(
            dict.lookup_with_context("grace", 3, false),
            vocab.get("grace").copied()
        );
        assert_eq!(
            dict.lookup_with_context("cliff", 3, false),
            vocab.get("cliff").copied()
        );
        assert_eq!(
            dict.lookup_with_context("Grace", 3, true),
            vocab.get("grace").copied()
        );
    }

    #[test]
    fn test_builtin_vocabulary_calibration_and_wwk1_parity() {
        let removed_diff1 = [
            "clamber",
            "coachman",
            "colossal",
            "hazy",
            "indistinct",
            "mischievous",
            "outlandish",
            "somber",
            "sphinx",
            "swig",
            "undoubted",
            "unease",
        ];
        for lemma in removed_diff1 {
            assert!(
                !BUILTIN_VOCABULARY.iter().any(|&(w, _, _)| w == lemma),
                "{lemma:?} should be removed from BUILTIN_VOCABULARY so WWK1 supplies its calibrated difficulty"
            );
        }

        // Verify WWK1 natural difficulties for removed overrides are > 1
        let dict = LemmaDictionary::new();
        for lemma in removed_diff1 {
            let (diff, _) = dict.lookup(lemma, 3).expect("must exist in WWK1");
            assert!(diff > 1, "{lemma:?} expected WWK1 diff > 1, got {diff}");
        }
    }

    #[test]
    fn test_cvc_orthography_and_min_word_len_boundaries() {
        let dict = LemmaDictionary::new();
        let vocab = VOCAB_MAP.get_or_init(parse_builtin_and_ground_truth_vocab);

        // CVC orthography helper boundary checks ("mat" vs "it" vs VVC/VCC/w-x-y)
        assert!(ends_in_single_vowel_consonant("mat"));
        assert!(ends_in_single_vowel_consonant("it"));
        assert!(ends_in_single_vowel_consonant("rop"));
        assert!(!ends_in_single_vowel_consonant("wait"));
        assert!(!ends_in_single_vowel_consonant("fast"));
        assert!(!ends_in_single_vowel_consonant("fox"));
        assert!(!ends_in_single_vowel_consonant("pay"));
        assert!(!ends_in_single_vowel_consonant("a"));

        // min_word_len = 3 boundary: 3-char words resolve if in VOCAB_MAP ("wry", "mat"),
        // whereas 2-char words/stems ("it", "its") are always rejected.
        assert_eq!(dict.lookup("it", 3), None);
        assert_eq!(dict.lookup("its", 3), None);
        assert_eq!(dict.lookup("wry", 3), Some((5, 51965)));
        assert_eq!(dict.lookup("mat", 3), vocab.get("mat").copied());
        assert_eq!(
            dict.lookup("mats", 3),
            vocab.get("mats").or_else(|| vocab.get("mat")).copied()
        );
    }

    #[test]
    fn test_es_stemming_sibilant_plus_e_and_single_s_recovery() {
        let dict = LemmaDictionary::new();
        let vocab = VOCAB_MAP.get_or_init(parse_builtin_and_ground_truth_vocab);

        // Positive -ze/-che/-she/-sse/-xe/-oe lookups that must fall through on bare stem Miss to +e
        for (inflected, base) in [
            ("galvanizes", "galvanize"),
            ("scrutinizes", "scrutinize"),
            ("utilizes", "utilize"),
            ("seizes", "seize"),
            ("avalanches", "avalanche"),
            ("caches", "cache"),
            ("canoes", "canoe"),
            ("finesses", "finesse"),
        ] {
            assert_eq!(
                dict.lookup(inflected, 3),
                vocab.get(base).copied(),
                "'{inflected}' must resolve to '{base}'"
            );
        }

        // Positive single-s -es lookups that must fall through on +e Miss to bare -s stem
        for (inflected, base) in [
            ("hiatuses", "hiatus"),
            ("nexuses", "nexus"),
            ("caucuses", "caucus"),
            ("biases", "bias"),
            ("aliases", "alias"),
        ] {
            assert_eq!(
                dict.lookup(inflected, 3),
                vocab.get(base).copied(),
                "'{inflected}' must resolve to '{base}'"
            );
        }

        // CommonStop short-circuiting and non-sibilant +e priority remain intact
        assert_eq!(dict.lookup("passes", 3), None);
        assert_eq!(dict.lookup("crosses", 3), None);
        assert_eq!(dict.lookup("boxes", 3), None);
        assert_eq!(dict.lookup("phones", 3), None);
        assert_eq!(dict.lookup("does", 3), None);
        assert_eq!(dict.lookup("goes", 3), None);
        assert_eq!(dict.lookup("poles", 3), vocab.get("pole").copied());

        // axes: bare stem "ax" is len 2 < min_word_len = 3 (Miss), falls through to +e ("axe")
        assert_eq!(dict.lookup("axes", 3), vocab.get("axe").copied());

        // -se words probe +e ("rose", "corpse", etc.) before single-s fallback (never "corps"/"curs")
        for (inflected, base) in [
            ("roses", "rose"),
            ("curses", "curse"),
            ("cases", "case"),
            ("corpses", "corpse"),
            ("muses", "muse"),
            ("loses", "lose"),
            ("uses", "use"),
        ] {
            assert_eq!(
                dict.lookup(inflected, 3),
                vocab.get(base).copied(),
                "'{inflected}' must resolve via +e '{base}' before bare stem"
            );
        }

        // Non-'s' non-sibilant stems never fall back to bare stem ("mat", "bit", "can")
        assert_eq!(dict.lookup("bites", 3), vocab.get("bite").copied());
        assert_eq!(dict.lookup("mates", 3), vocab.get("mate").copied());
        assert_eq!(dict.lookup("canes", 3), vocab.get("cane").copied());
    }

    #[test]
    fn test_is_plural_all_upper_and_acronym_plural_gating() {
        for valid in [
            "LEDs", "APIs", "URLs", "CPUs", "PCs", "ATMs", "ROMs", "IDEs", "CD-ROMs",
        ] {
            assert!(
                is_plural_all_upper(valid),
                "is_plural_all_upper({valid:?}) must be true"
            );
        }
        for invalid in [
            "Leds", "leds", "LED", "LEDS", "Ms", "Us", "Los", "Grace", "s", "",
        ] {
            assert!(
                !is_plural_all_upper(invalid),
                "is_plural_all_upper({invalid:?}) must be false"
            );
        }

        let dict = LemmaDictionary::new();
        let vocab = VOCAB_MAP.get_or_init(parse_builtin_and_ground_truth_vocab);

        for lower_or_title in [
            "leds", "Leds", "urls", "Urls", "roms", "atms", "cpus", "apis", "dvds", "ide", "Ide",
            "usbs", "Usbs",
        ] {
            assert_eq!(
                dict.lookup_with_context(lower_or_title, 3, true),
                None,
                "sentence-start {lower_or_title:?} must be gated as acronym"
            );
            assert_eq!(
                dict.lookup_with_context(lower_or_title, 3, false),
                None,
                "mid-sentence {lower_or_title:?} must be gated as acronym"
            );
        }

        // "ides" is itself a direct English lemma in WWK1 ("Ides of March"), whereas "IDE" / "IDEs"
        // are allowed when uppercase.
        assert_eq!(
            dict.lookup_with_context("ides", 3, true),
            vocab.get("ides").copied()
        );

        for (plural, stem) in [
            ("LEDs", "led"),
            ("URLs", "url"),
            ("ROMs", "rom"),
            ("ATMs", "atm"),
            ("CPUs", "cpu"),
            ("LEDS", "led"),
            ("LED's", "led"),
            ("LEDs'", "led"),
            ("CD-ROMs", "cd-rom"),
        ] {
            assert_eq!(
                dict.lookup_with_context(plural, 3, false),
                vocab.get(stem).copied(),
                "mid-sentence {plural:?} must resolve via {stem:?}"
            );
            assert_eq!(
                dict.lookup_with_context(plural, 3, true),
                vocab.get(stem).copied(),
                "sentence-start {plural:?} must resolve via {stem:?}"
            );
        }

        assert_eq!(
            dict.lookup_with_context("APIs", 3, false),
            dict.lookup("API", 3),
            "mid-sentence 'APIs' must not be suppressed by Title-Case guard"
        );
        assert_eq!(
            dict.lookup_with_context("APIs", 3, true),
            dict.lookup("API", 3),
            "sentence-start 'APIs' must match 'API'"
        );

        // Mid-sentence Title-Case proper nouns remain suppressed
        for proper_noun in ["Ms", "Los", "Gus", "Grace"] {
            assert_eq!(
                dict.lookup_with_context(proper_noun, 3, false),
                None,
                "mid-sentence proper noun {proper_noun:?} must remain suppressed"
            );
        }
    }

    #[test]
    fn test_vcc_3letter_doubled_consonant_stemming_guard() {
        let dict = LemmaDictionary::new();

        // 3-letter VCC doubled-consonant stems resolve cleanly ("err", "ebb", "eff", "ell")
        assert_eq!(dict.lookup("erred", 3), Some((4, 11098)));
        assert_eq!(dict.lookup("ebbed", 3), Some((5, 13129)));
        assert_eq!(dict.lookup("effed", 3), Some((3, 79287)));
        assert_eq!(dict.lookup("elled", 3), Some((4, 79913)));
        // "inning" is a direct WWK1 entry; "inned" undoubles to stopword "in" in Step 4(c).
        assert_eq!(dict.lookup("inning", 3), Some((3, 23983)));
        assert_eq!(dict.lookup("inned", 3), None);

        // Common absent VCC verbs return None (not in WWK1/BUILTIN_VOCABULARY)
        assert_eq!(dict.lookup("added", 3), None);
        assert_eq!(dict.lookup("adding", 3), None);
        assert_eq!(dict.lookup("egged", 3), None);
        assert_eq!(dict.lookup("egging", 3), None);
        assert_eq!(dict.lookup("odded", 3), None);

        // Regression guards: consonant-initial 3-letter acronyms and double-vowel stems blocked;
        // "abbed" still falls through to "abbe" via +e.
        assert_eq!(dict.lookup("cnned", 3), None);
        assert_eq!(dict.lookup("wwwed", 3), None);
        assert_eq!(dict.lookup("booing", 3), None);
        assert_eq!(dict.lookup("seeing", 3), None);
        assert_eq!(dict.lookup("abbed", 3), Some((2, 79008)));
    }

    #[test]
    fn test_doubled_consonant_and_common_lemma_false_positive_guards() {
        let dict = LemmaDictionary::new();
        let vocab = VOCAB_MAP.get_or_init(parse_builtin_and_ground_truth_vocab);

        // "Telling" / "telling" must stop on common lemma "tell" instead of undoubling to "tel"
        assert_eq!(dict.lookup("Telling", 3), None);
        assert_eq!(dict.lookup("telling", 3), None);
        assert_eq!(dict.lookup_with_context("telling", 3, false), None);

        // "-ss" words must never strip a single 's' ("discuss" -> "discus") or undouble to "discus"
        for word in ["discuss", "discussed", "discussing"] {
            assert_eq!(
                dict.lookup(word, 3),
                None,
                "{word:?} must not falsely match 'discus'"
            );
        }

        // Common everyday verbs whose inflections previously collided with unrelated homographs
        for word in [
            "improved",
            "improving",
            "rented",
            "renting",
            "traded",
            "trading",
            "plated",
            "shaded",
            "slaved",
            "graded",
            "stated",
            "staged",
            "spared",
            "sloped",
            "aided",
            "belled",
            "massed",
            "shined",
            "scared",
            "primed",
            "casting",
            "suited",
        ] {
            assert_eq!(
                dict.lookup(word, 3),
                None,
                "common word {word:?} must stop on its everyday lemma"
            );
        }

        // Natural double-letter lemmas (-ll/-ss/-ff/-zz) must resolve to the true lemma, not truncated stems
        for (inflected, expected_lemma) in [
            ("culled", "cull"),
            ("culling", "cull"),
            ("polled", "poll"),
            ("installed", "install"),
            ("canvassed", "canvass"),
            ("lolled", "loll"),
            ("lolling", "loll"),
            ("palled", "pall"),
            ("palling", "pall"),
        ] {
            assert_eq!(
                dict.lookup(inflected, 3),
                vocab.get(expected_lemma).copied(),
                "{inflected:?} must resolve to {expected_lemma:?}"
            );
        }
        assert_eq!(dict.lookup("milled", 3), vocab.get("milled").copied());
        assert_eq!(dict.lookup("milling", 3), vocab.get("milling").copied());

        // CVC-doubled verbs still undouble cleanly
        assert_eq!(dict.lookup("charring", 3), vocab.get("char").copied());
        assert_eq!(dict.lookup("jarred", 3), vocab.get("jar").copied());
        assert_eq!(dict.lookup("compelled", 3), vocab.get("compel").copied());
        assert_eq!(dict.lookup("hopped", 3), vocab.get("hop").copied());
        assert_eq!(dict.lookup("setting", 3), None);
        assert_eq!(dict.lookup("putting", 3), None);
    }
}
