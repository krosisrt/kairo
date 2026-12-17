# Generates the differential fixture for the Rust port of CPython's re compiler
# (src/regex_check/python/). Run with CPython 3.13:
#   python3 -I gen_cases.py > cases.json            the fixture the tests read
#   python3 -I gen_cases.py fuzz SEED COUNT > x.json  random cases only, for a
#       wider sweep (KAIRO_PY_RE_CASES=x.json cargo test … -- --ignored)
import json, random, re, sys, time, warnings
warnings.simplefilter("ignore")

FLAGS = {"i": re.I, "m": re.M, "s": re.S, "x": re.X}
cases = []

def run(p, f="", texts=("",), rep=None):
    fl = 0
    for ch in f:
        fl |= FLAGS[ch]
    try:
        r = re.compile(p, fl)
    except re.error as e:
        cases.append({"p": p, "f": f, "t": texts[0], "r": rep, "e": [str(e), e.pos]})
        return
    except (OverflowError, ValueError, RecursionError) as e:
        cases.append({"p": p, "f": f, "t": texts[0], "r": rep, "e": [str(e), None]})
        return
    re.purge()
    names = [None] * (r.groups + 1)
    for n, i in r.groupindex.items():
        names[i] = n
    for t in texts:
        started = time.time()
        ms = []
        for m in r.finditer(t):
            gs = []
            for i in range(1, r.groups + 1):
                s, e = m.span(i)
                gs.append(None if s < 0 else [s, e])
            ms.append([m.start(), m.end(), gs])
        out = None
        if rep is not None:
            try:
                out = r.sub(rep, t)
            except (re.error, IndexError) as e:
                out = "(the replacement failed: %s)" % e
        if FUZZ and time.time() - started > 0.2:
            # Catastrophic backtracking in CPython too: a speed test, not a check.
            print("skipped (slow in CPython): %r on %r" % (p, t), file=sys.stderr)
            continue
        cases.append({"p": p, "f": f, "t": t, "r": rep, "e": None, "n": names, "m": ms, "o": out})

FUZZ = len(sys.argv) > 1 and sys.argv[1] == "fuzz"

# ── Errors: every message of the parser and compiler ─────────────────────────
for p in ([] if FUZZ else [
    "a\\", "\\", "(?P<>a)", "(?P=)", "(?P<abc", "(?P<", "(?P<1a>x)", "(?P<a-b>x)", "(?P<a\\b>x)",
    "(?P<a\x01>x)", "(?P<a'>x)", "(?P<é>x)(?P=é)", "(?P<a\u2028>x)", "(?P<a\U0001F600>x)",
    "\\x4", "\\x", "\\u12", "\\U1234", "[\\x4]", "[\\u12g]", "\\U00110000", "[\\U00110000]",
    "\\N", "\\Nx", "\\N{}", "\\N{NOPE}", "[\\N{NOPE}]", "\\N{EM DASH", "\\N{LATIN CAPITAL LETTER A WITH MACRON AND GRAVE}",
    "\\777", "[\\777]", "\\400", "[\\8]", "[\\9]", "\\q", "[\\q]", "[\\A]", "[\\Z]", "[\\B]", "\\E", "\\_",
    "\\2", "(a)\\2", "(a)\\10", "(?(2)a)", "(?(99999999999999999999)a)", "(?(00)a)",
    "(a\\1)", "(?P<n>(?P=n))", "(?<=(a)\\1)", "(?<=\\1(a))", "(a)(?<=(?(1)b|c))", "(?<=(?(2)b|c)(d))",
    "(?P=x)", "(?(x)a)", "(?(1a)a)", "(?(-1)a)",
    "[a", "[a-", "[", "[^", "[]", "[^]", "[a-z", "[z-a]", "[\\d-z]", "[a-\\d]", "[\\w-]", "[%--]",
    "a{3,2}", "a{4294967295}", "a{4294967294}", "a{1,4294967295}", "a{99999999999999999999}",
    "*", "^*", "(*)", "a|*", "$+", "\\b*", "\\A?", "(?:)*", "a**", "a{2}{3}", "a*?*", "a++*", "a?+?",
    "(?", "(?P", "(?<", "(?P>x)", "(?<x", "(?<\\d", "(?Q", "(?\\x)", "(?P\\x)",
    "(?#abc", "(?#a\\)b)", "(a", "(?=a", "(?(1)a", "((a)", "(?:a|b", "a)", "a))",
    "(?(0)a)", "(a)(?(1)a|b|c)", "a(?i)", "(?i)a(?m)", "a|(?i)b", "(?i)(?x)a", "((?i)a)",
    "(?L)", "(?aL)", "(?au)", "(?ua)", "(?i", "(?i!", "(?iq)", "(?i\\i)", "(?-q:a)", "(?-", "(?-)", "(?-1:a)",
    "(?-a:x)", "(?-u:x)", "(?-i", "(?-i)", "(?-ix", "(?i-i:a)", "(?im-sm:a)", "(?-é:a)", "(?é)",
    "(?P<a>x)(?P<a>y)", "(?<=a+)b", "(?<=a|bc)d", "(?<!a*)b", "(?<=a{4294967294}aa)", "(?<=(?P<x>a)(?P=x))b",
    "(?u)(?a)x", "(?a)(?u)x", "(?a:(?u:x))", "(?u:(?a:x))",
    "a\n(b", "a\nb\n[c", "x\n\n\\", "(?x)a #c\n(b", "(?i)\n)",
    "(?<=a|b)c", "(?<=(?:ab|cd))e", "(?<!\\d)x", "(?<=\\b)a",
    "(?<id>\\d+)", "(?<", "(?<=", "(?<!", "(?P=1)", "(?P<1>a)",
]):
    run(p, "", ("", "abc"))

for n in ([] if FUZZ else (100, 300, 480, 490, 495, 500, 520, 700)):
    run("(" * n + "a" + ")" * n, "", ("a",))
    run("(?:" * n + "a" + ")" * n, "", ("a",))
for n in ([] if FUZZ else (494, 495, 496)):
    run("(?=" * n + "a" + ")" * n, "", ("a",))
    run("(" * n + "\\x41" + ")" * n, "", ("A",))
    run("(" * n + "[\\x41]" + ")" * n, "", ("A",))
    run("(" * n + ")" * n, "", ("",))
for n in ([] if FUZZ else (300, 989, 990, 991, 1000)):
    run("(a)" + "(?(1)" * n + "b" + ")" * n, "", ("ab",))

# ── Matching ─────────────────────────────────────────────────────────────────
T1 = "The quick brown fox jumps over the lazy dog. THE END\nline two 42\n"
M = [
    ("a", "", ["", "a", "banana", "AAA"]),
    ("", "", ["", "abc"]),
    ("x*", "", ["", "axxb", "xx"]),
    ("a|", "", ["abca"]),
    ("|a", "", ["abca"]),
    ("\\b", "", ["", "ab cd", " "]),
    ("\\B", "", ["", "ab cd", " ", "a"]),
    ("^", "m", ["", "a\nb\n", "\n\n"]),
    ("$", "m", ["", "a\nb\n", "\n\n"]),
    ("$", "", ["a\nb\n", "a\n", "\n"]),
    ("^$", "m", ["\n\n", "a\n\nb"]),
    ("\\Aa|b\\Z", "", ["ab", "a\nb\n", "b"]),
    ("the", "i", [T1]),
    ("\\w+", "", [T1, "naïve café ﬁ ²³ ٣ _x"]),
    ("\\d+", "", ["12 ٣٤ ௫ ¹ 5"]),
    ("\\s+", "", ["a \t\n\r\x0b\x0c\x1c\x1d\x1e\x1f\x85\xa0\u2003\u2028b"]),
    ("\\S+|\\W+|\\D+", "", ["ab 12 €"]),
    ("(?a)\\w+", "", ["naïve café"]),
    ("(?a:\\w+)\\w", "", ["naïve"]),
    ("(?a)\\d\\s\\b", "", ["٣ 1 x"]),
    ("(?a)[\\w\\d]+", "", ["éa1٣"]),
    (".", "", ["a\nb"]),
    (".", "s", ["a\nb"]),
    ("a.c", "", ["abc a\nc"]),
    ("(?s:.)(?-s:.)", "", ["\n\n\na"]),
    ("(a)(b)?", "", ["ab a"]),
    ("(a)|(b)", "", ["ab"]),
    ("(?:(a)|b)+", "", ["ab", "ba"]),
    ("(a*)*", "", ["aaa", "b"]),
    ("(a*)+", "", ["aaa", "b"]),
    ("(a|b)*?c", "", ["abac"]),
    ("(?P<word>\\w+)\\s(?P=word)", "", ["hello hello world world x"]),
    ("(\\w)\\1", "", ["aabbcd"]),
    ("(\\w)\\1", "i", ["aAbBcd"]),
    ("(?i)(ſ)\\1", "", ["sſ ſs ss SS"]),
    ("(a)?(?(1)b|c)", "", ["ab c b"]),
    ("(?P<q>')?\\w+(?(q)')", "", ["'ab' cd 'ef"]),
    ("(a)?(?(1)b|)", "", ["ab a"]),
    ("(?(1)a|b)(x)?", "", ["bx b"]),
    ("a(?=b)", "", ["ab ac"]),
    ("a(?!b)", "", ["ab ac a"]),
    ("(?<=a)b", "", ["ab cb b"]),
    ("(?<!a)b", "", ["ab cb b"]),
    ("(?<=(a))b", "", ["ab"]),
    ("(?<=\\d{3})x", "", ["123x 12x"]),
    ("(?<=ab|cd)e", "", ["abe cde xe"]),
    ("(?<=a(?=b)b)c", "", ["abc"]),
    ("(?=(\\w+))\\w", "", ["ab"]),
    ("(?!)", "", ["ab"]),
    ("(?=)", "", ["ab"]),
    ("a(?#comment)b", "", ["ab"]),
    ("(?>a+)b", "", ["aaab", "aaa"]),
    ("(?>a|ab)c", "", ["abc ac"]),
    ("a++b", "", ["aaab"]),
    ("a++a", "", ["aaaa"]),
    ("(?:ab)++a", "", ["ababa"]),
    ("a*+", "", ["aaa b"]),
    ("a?+a", "", ["a aa"]),
    ("(ab|a)*+b", "", ["abab", "aab"]),
    ("(a|ab)(c|bcd)(d*)", "", ["abcd"]),
    ("a{2}", "", ["aaaaa"]),
    ("a{2,}", "", ["aaaaa"]),
    ("a{,2}", "", ["aaaaa"]),
    ("a{2,3}?", "", ["aaaaa"]),
    ("a{2,3}+", "", ["aaaaa"]),
    ("a{,}", "", ["aaa"]),
    ("a{}", "", ["a{}"]),
    ("a{", "", ["a{"]),
    ("a{1", "", ["a{1"]),
    ("a{1,2", "", ["a{1,2"]),
    ("a{x}", "", ["a{x}"]),
    ("{1}", "", ["{1}"]),
    ("x{0}", "", ["x"]),
    ("(?:a{0})*", "", ["aa"]),
    ("[]a]", "", ["]a"]),
    ("[^]a]", "", ["]ab"]),
    ("[a-]", "", ["a-b"]),
    ("[-a]", "", ["a-b"]),
    ("[a\\-z]", "", ["a-zb"]),
    ("[\\d-]", "", ["1-a"]),
    ("[\\w-]+", "", ["a-b c"]),
    ("[\\]]", "", ["]"]),
    ("[\\b]", "", ["\b"]),
    ("[.]", "", [".a"]),
    ("[\\x41-\\x43]", "", ["ABCD"]),
    ("[\\0-\\x1f]", "", ["\x00\x1fa"]),
    ("[\\101]", "", ["A"]),
    ("\\101\\0\\08\\1018", "", ["A\x00\x008A8"]),
    ("\\x41\\u00e9\\U0001F600", "", ["Aé😀"]),
    ("\\a\\b", "", ["\x07\x08"]),
    ("[\\a\\f\\n\\r\\t\\v]+", "", ["\x07\x0c\n\r\t\x0b"]),
    ("\\N{EM DASH}", "", ["a—b"]),
    ("\\N{em dash}", "", ["a—b"]),
    ("[\\N{LATIN SMALL LETTER A}-\\N{LATIN SMALL LETTER C}]", "", ["abcd"]),
    ("\\N{LINE FEED}", "", ["\n"]),
    ("\\N{BYTE ORDER MARK}", "", ["\ufeff"]),
    ("\\N{HANGUL SYLLABLE GA}", "", ["가"]),
    ("\\N{CJK UNIFIED IDEOGRAPH-4E00}", "", ["一"]),
    ("\\N{GRINNING FACE}", "", ["😀"]),
    ("\\$\\^\\.\\*\\é\\-\\ ", "", ["$^.*é- "]),
    ("é+", "", ["ééé"]),
    ("😀+", "", ["a😀😀b"]),
    ("[😀-😂]", "", ["😁"]),
    # IGNORECASE, Unicode
    ("s", "i", ["sSſ"]),
    ("ſ", "i", ["sSſ"]),
    ("k", "i", ["kK\u212a"]),
    ("K", "i", ["kK\u212a"]),
    ("\u212a", "i", ["kK\u212a"]),
    ("[\u212a]", "i", ["kK"]),
    ("\u2126|\u212b", "i", ["\u03c9\u00e5\u2126\u212b"]),
    ("i", "i", ["iIİı"]),
    ("ı", "i", ["iIİı"]),
    ("İ", "i", ["iIİı i̇"]),
    ("σ", "i", ["σςΣ"]),
    ("ς", "i", ["σςΣ"]),
    ("Σ+", "i", ["σςΣ"]),
    ("µ", "i", ["µμΜ"]),
    ("ß", "i", ["ßẞss"]),
    ("ǅ", "i", ["ǄǅǆDž"]),
    ("θ", "i", ["θϑΘϴ"]),
    ("ﬅ", "i", ["ﬅﬆ"]),
    ("\u0149", "i", ["\u0149\u02bcN"]),
    ("\u01f0", "i", ["\u01f0J"]),
    ("\u0390", "i", ["\u0390\u1fd3\u0399"]),
    ("\u1f80", "i", ["\u1f80\u1f88\u1f00"]),
    ("[\u1f80-\u1f87]+", "i", ["\u1f88\u1f8f\u1f00"]),
    ("[\u00df\ufb00-\ufb06]+", "i", ["\u1e9e\ufb05S"]),
    ("(\u00df)\\1", "i", ["\u00df\u1e9e"]),
    ("[^\u00df]", "i", ["\u1e9ex"]),
    ("\u0130", "i", ["i\u0130I"]),
    ("[\u0130]", "i", ["i\u0130I"]),
    ("[a-z]+", "i", ["ſ\u212akİı"]),
    ("[^a-z]+", "i", ["ſ\u212akİı1"]),
    ("[s]", "i", ["sSſ"]),
    ("[^s]", "i", ["sSſx"]),
    ("[k-l]", "i", ["\u212a"]),
    ("[ſ]", "i", ["sS"]),
    ("[Ā-ſ]+", "i", ["ĀāsSſ"]),
    ("[α-ω]+", "i", ["ΑΩϐϑ"]),
    ("[𐐀-𐐏]+", "i", ["𐐨𐐀𐐷"]),
    ("𐐀", "i", ["𐐨𐐀"]),
    ("[𐐨]", "i", ["𐐀"]),
    ("[^𐐨]", "i", ["𐐀x"]),
    ("[\\U00010400-\\U00010427]", "i", ["𐐨"]),
    ("[a-zA-Z0-9_\\U00010400]", "i", ["𐐨a"]),
    ("[^\\x00-\\x7f]+", "i", ["aé😀\u212a"]),
    ("[\\u0100-\\u0200\\u0400-\\u0500\\u3000]+", "", ["ĀЀ\u3000a"]),
    ("[\\u0100-\\u0200\\u0400-\\u0500\\u3000]+", "i", ["āѐ\u3000aſ"]),
    ("[abcxyz]", "", ["azq"]),
    ("[a-cx-z0-5_]+", "", ["az05_q"]),
    ("[ace]", "", ["abcde"]),
    ("[ace]", "i", ["ABCDE"]),
    ("[\\s\\d]", "i", ["1 x"]),
    ("[^\\W\\d]+", "", ["ab12_c"]),
    ("(?i)[^\\W\\d_]+", "", ["Ab12_c"]),
    ("x|y|z", "", ["axyz"]),
    ("ab|ac|ad", "", ["ab ac ad ae"]),
    ("a(?:b|c)|ad", "", ["ab ac ad"]),
    ("(?i:ab|AC)", "", ["Ab aC"]),
    ("a|[bc]|\\d", "", ["ab1"]),
    ("[^a]|b", "", ["ab"]),
    ("(?a)[a-z]+", "i", ["ſ\u212akab"]),
    ("(?a)k", "i", ["kK\u212a"]),
    ("(?a)(\\w)\\1", "i", ["k\u212a kK"]),
    ("(\\w)\\1", "i", ["k\u212a kK"]),
    ("(?a:é)", "i", ["éÉ"]),
    ("(?i:a)b", "", ["Ab AB"]),
    ("(?-i:a)b", "i", ["Ab aB"]),
    ("a(?i)b", "", ["aB"]),
    ("(?i)a(?-i:b)", "", ["Ab AB"]),
    ("(?x) a b # comment\n c", "", ["abc"]),
    ("a b", "x", ["ab a b"]),
    ("a\\ b", "x", ["a b"]),
    ("[ ]", "x", [" "]),
    ("a#b", "x", ["a#b a"]),
    ("(?x: a b ) c", "", ["ab c abc"]),
    ("(?-x: a b ) c", "x", [" a b c"]),
    ("a|(?x) b", "", ["a b"]),
    ("(?x)a | b", "", ["a b"]),
    ("x # a)\ny", "x", ["xy"]),
    ("a{1, 2}", "x", ["aa"]),
    ("a{1,2}", "x", ["aaa"]),
    ("(?m)^a$", "", ["a\nb\na"]),
    ("(?s).+", "", ["a\nb"]),
    ("(?ims)^A.$", "", ["x\na\n"]),
    ("^", "", ["ab"]),
    ("$", "", ["ab\n"]),
    ("\\Z", "", ["ab\n"]),
    ("a\\Z|b$", "m", ["a\nb\n"]),
    ("\\bfoo\\b", "", ["foo foobar barfoo foo."]),
    ("\\Bo\\B", "", ["foo boob"]),
    ("(?a)\\bé", "", ["xé é"]),
    ("\\bé", "", ["xé é"]),
    ("\\w+(?=,)|\\d", "", ["a,b,1"]),
    ("(?:a|b)*c", "", ["ababc"]),
    ("((a)|(b))*", "", ["ab"]),
    ("(a)|b", "", ["b"]),
    ("(a)*", "", ["aaa"]),
    ("(?:(a)|(b))*", "", ["abba"]),
    ("(a(b)?)+", "", ["aba"]),
    ("(?:x(a)?)*", "", ["xax"]),
    ("(a)+?b", "", ["aab"]),
    ("(\\d+)(?:,(\\d+))*", "", ["1,2,3"]),
    ("^(a+)+$", "", ["aaaa"]),
    ("(.*?),(.*)", "", ["a,b,c"]),
    ("(?P<a>a)(?P<b>b)?(?P<c>c)", "", ["ac abc"]),
    ("(?<!^)(?=[A-Z])", "", ["helloWorldFooBar"]),
    ("\\d{3}-\\d{4}", "", ["555-1234 and 555-12345"]),
    ("[A-Z][a-z]+", "", ["Hello World Ünïcödé Émile"]),
    ("[A-Z][a-z]+", "i", ["Hello World Ünïcödé Émile"]),
    ("user_id=(\\d+)", "", ["login user_id=4821\nsession user_id=4821\ndenied user_id=77\n"]),
    ("(?<=user_id=)(\\d+)", "", ["a user_id=4821 b user_id=77"]),
    ("\\s*", "", ["a b  c"]),
    ("\\w*", "", ["ab cd"]),
    ("a*?", "", ["aa"]),
    ("(?:)", "", ["ab"]),
    ("()", "", ["ab"]),
    ("(|a)", "", ["ab"]),
    ("(a|)", "", ["ab"]),
    ("b*|a", "", ["ab"]),
    ("\\b|a", "", ["ab a"]),
    ("$|a", "", ["a"]),
    ("x*(?=a)", "", ["xxa a"]),
    ("(?=a)|a", "", ["aa"]),
    # Where the vendored matcher (sre/) was fixed.
    ("([\\d_]*)*?(?:\\w[a-z])", "", ["_ ", "x_ab", "sK1Akaas_ 1Ka"]),
    ("(?:(?:a|b)*x)*?y", "", ["abxaxy"]),
    ("(a*)*?b", "", ["xxb", "aab"]),
    ("(a|)*?x", "", ["yx"]),
    ("([^b]{,2}?){1,3}", "", ["-", "-ba. c"]),
    ("(a??){1,3}", "", ["a"]),
    ("(a?){2,3}b", "", ["ab", "b"]),
    ("\\w((?!\u00df_)[\\d_]((?![a-c\u00e9]{2}?)\\w(?m:^){,2}?)*)", "", ["kb\u00e9\u00c9S\u1e9ea_bSSa\u00e9aK"]),
    ("(?:(?!ab)(\\w))*", "", ["xyabz"]),
    ("\\B", "", [""]),
    ("\\B|x", "", ["", "x"]),
]
for p, f, texts in ([] if FUZZ else M):
    run(p, f, tuple(texts))

# Literal prefixes (INFO blocks), overlapping prefixes, prefix skips.
for p in [] if FUZZ else ["abcabd", "aab", "abab", "aaa", "(ab)c", "a(bc)d", "(?:ab)(c)", "ab(?i)", "(?i)ab", "ab(?i:c)d",
          "(a)(b)c", "abc|abd", "x(?:y|z)", "[a]bc", "(?:abc)+", "(?:ab){2}", "a\\d", "ab*", "(?:a|b)c",
          "\\x00ab", "(?i:ab)c", "ab(?-i:c)", "😀😀x", "(?s:ab)c", "(?a)ab", "abc(?=d)", "(abc)?", "ab(?:)c"]:
    run(p, "", ("abcabdabcabdaab aaab abab abababab x00abc AbC abd 😀😀x abcd",))
    run(p, "i", ("ABCABD abcABD AAB 😀😀X ABCD",))

# Replacements
R = [
    ("(\\d{4})-(\\d{2})-(\\d{2})", "\\3/\\2/\\1", "on 2026-11-13."),
    ("(?P<y>\\d+)", "<\\g<y>>", "a 12 b 345"),
    ("(?P<y>\\d+)", "<\\g<1>><\\g<0>>", "a 12"),
    ("(a)|b", "[\\1]", "ab"),
    ("x*", "-", "abxd"),
    ("", "-", "abc"),
    ("a", "\\n\\t\\\\", "a"),
    ("a", "\\.", "a"),
    ("a", "\\0\\01\\012\\101\\1011", "a"),
    ("(a)", "\\10", "a"),
    ("(a)(b)(c)(d)(e)(f)(g)(h)(i)(j)", "\\10\\1", "abcdefghij"),
    ("a", "\\g", "a"), ("a", "\\g<", "a"), ("a", "\\g<a", "a"), ("a", "\\g<>", "a"),
    ("a", "\\g<1a>", "a"), ("a", "\\g<x>", "a"), ("a", "\\g<5>", "a"), ("a", "\\5", "a"),
    ("a", "\\q", "a"), ("a", "\\777", "a"), ("a", "x\\", "a"), ("a", "\\g<99999999999>", "a"),
    ("a", "\\g<0000>", "a"), ("a", "\\g<١>", "a"), ("a", "x\n\\q", "a"), ("a", "\\u0041", "a"),
    ("(?P<n>a)", "\\g<n>\\g<n>", "aa"), ("a", "é😀", "bab"), ("a", "", "aaa"), ("z", "\\q", "abc"),
    ("(a)|(b)", "\\2\\1", "ab"), ("(a)", "\\01", "a"), ("(a)", "\\g<1>0", "a"), ("é", "e", "éé"),
]
for p, rep, t in ([] if FUZZ else R):
    run(p, "", (t,), rep)

# ── Random patterns ──────────────────────────────────────────────────────────
rng = random.Random(int(sys.argv[2]) if FUZZ else 20261115)
COUNT = int(sys.argv[3]) if FUZZ else 700
ATOMS = ["a", "b", "c", "A", "é", "É", "ſ", "K", "\u212a", "k", "s", "S", "1", "_", " ", ".", "\\d", "\\w", "\\s", "\\W", "\\D",
         "\\b", "\\B", "^", "$", "\\A", "\\Z", "[a-c]", "[^b]", "[\\d_]", "[ſk]", "[A-Z]", "[^\\w]", "\\.", "\\n",
         "(?i:a)", "(?-i:b)", "(?a:\\w)", "\\x61", "[a-cé]", "[\\u00c0-\\u017f]", "\\N{LATIN SMALL LETTER A}",
         "[\\s\\S]", "[^\\n]", "\\101", "[\\0-\\x20]", "[ß-ÿ]", "[\\u0100-\\uffff]", "\\u00df", "[^ab\\d]",
         "(?s:.)", "(?m:^)", "(?m:$)", "(?x: a )", "[a-z\\u212a]", "ß", "ẞ", "[.-]", "[^.\\s]", "\\-"]
TEXT_ALPHA = "aabbcAÉéſKk\u212aSs1_ .\n-ßẞ"

def gen(depth, groups):
    n = rng.randint(1, 4)
    parts = []
    for _ in range(n):
        r = rng.random()
        if depth < 3 and r < 0.12:
            kind = rng.choice(["(", "(?:", "(?>", "(?=", "(?!", "(?P<g%d>" % len(groups)])
            inner = gen(depth + 1, groups)
            if kind == "(" or kind.startswith("(?P<"):
                groups.append(1)
            parts.append(kind + inner + ")")
        elif depth < 3 and r < 0.17:
            parts.append(gen(depth + 1, groups) + "|" + gen(depth + 1, groups))
        elif depth < 3 and r < 0.20:
            body = rng.choice(["a", "ab", "\\d", "[ab]", "(?:a|bc)", "a{2}"])
            parts.append(rng.choice(["(?<=", "(?<!"]) + body + ")")
        elif r < 0.25 and groups:
            parts.append("\\%d" % rng.randint(1, len(groups)))
        elif depth < 3 and r < 0.28 and groups:
            parts.append("(?(%d)%s|%s)" % (rng.randint(1, len(groups) + 1), gen(depth + 1, groups), gen(depth + 1, groups)))
        else:
            parts.append(rng.choice(ATOMS))
        if rng.random() < 0.35:
            q = rng.choice(["*", "+", "?", "{2}", "{1,3}", "{,2}", "{2,}"])
            q += rng.choice(["", "", "?", "+"])
            parts[-1] += q
    return "".join(parts)

for k in range(COUNT):
    groups = []
    p = gen(0, groups)
    f = "".join(c for c in "imsx" if rng.random() < 0.25)
    texts = tuple("".join(rng.choice(TEXT_ALPHA) for _ in range(rng.randint(0, 30 if FUZZ else 14))) for _ in range(2))
    rep = None
    if rng.random() < 0.2:
        rep = rng.choice(["<\\g<0>>", "[\\1]", "-", "\\g<1>\\g<1>", "x\\n"])
    run(p, f, texts, rep)

json.dump(cases, sys.stdout, ensure_ascii=False, separators=(",", ":"))
sys.stdout.write("\n")
print("cases: %d" % len(cases), sys.version, file=sys.stderr)
