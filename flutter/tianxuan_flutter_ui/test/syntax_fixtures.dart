// Synthetic texts only. Each expected value lists overlays in emitted order;
// a nonempty text also has a base style over its whole UTF-16 range.
const syntaxExamples =
    <(String title, String extension, String text, String overlays)>[
      ("empty draft", "kt", "", ""),
      (
        "plain punctuation and unknown words",
        "txt",
        "low lower_case ¿?:\t",
        "",
      ),
      (
        "priority: keyword, built-in type, capitalized identifier, call",
        "rs",
        "fun( String( from( True( Foo( A( A x_2( run ( run(",
        "keyword:0-3 type:5-11 keyword:13-17 keyword:19-23 type:25-28 function:30-31 function:35-38 function:46-49",
      ),
      (
        "uppercase start and unknown long identifiers",
        "kt",
        "lowerThanYou( IndependentType( a_1( _ K Δ2 Éß 数字(",
        "function:0-12 type:14-29 function:31-34 type:40-42 type:43-45 function:46-48",
      ),
      (
        "non-ASCII digit, underscore and surrogate boundaries",
        "kt",
        "🧩if😀_x٣( 再见( Éclat 𝔸if ２.٣F",
        "keyword:2-4 function:6-9 function:11-13 type:15-20 keyword:23-25 number:26-30",
      ),
      (
        "line comments include CR but exclude LF",
        "dart",
        "13 // if \r\nfun//\"text\"",
        "number:0-2 comment:3-10 keyword:11-14 comment:14-22",
      ),
      (
        "hash on Python and no SQL comment",
        "Py",
        "# if \r\n-- if #next",
        "comment:0-6 keyword:10-12 comment:13-18",
      ),
      (
        "hash is punctuation on general extensions",
        "KT",
        "#if --fun //type",
        "keyword:1-3 keyword:6-9 comment:10-16",
      ),
      (
        "SQL only dashes",
        "SqL",
        "-- if\r\n#where --more",
        "comment:0-6 keyword:8-13 comment:14-20",
      ),
      (
        "comment delimiters, including overlap and truncated tail",
        "kt",
        "/*/if/*a\n*/2/*pending",
        "comment:0-3 keyword:3-5 comment:5-11 number:11-12 comment:12-21",
      ),
      (
        "nesting unsupported, first close wins",
        "kt",
        "/* A /*inner*/ if */return",
        "comment:0-14 keyword:15-17 keyword:20-26",
      ),
      (
        "all general quote kinds",
        "js",
        "\"a\\\"b\" 'b\\'c' `cmd\nif` return",
        "string:0-6 string:7-13 string:14-22 keyword:23-29",
      ),
      (
        "unescaped LF stops single and double quotes",
        "js",
        "'a\nif \"b\r\nreturn 'tail\\",
        "string:0-2 keyword:3-5 string:6-9 keyword:10-16 string:17-23",
      ),
      (
        "escaped LF continues a single-line string",
        "kt",
        "\"one\\\nif\" fun",
        "string:0-9 keyword:10-13",
      ),
      (
        "numeral vocabulary is deliberately not full hexadecimal",
        "cpp",
        "0xBAbAFfL_ 0xCAFE 1.2e+3 -4 .9 7Lx9",
        "number:0-10 number:11-13 type:13-17 number:18-21 number:23-24 number:26-27 number:29-30 number:31-35",
      ),
      (
        "decimal starts must be Kotlin digits",
        "ts",
        "a1 １２ Ⅲ ⒌ ｘ２( ٠٠٧ #6",
        "number:3-5 function:10-12 number:14-17 number:19-20",
      ),
      (
        "extensions are not paths or dotted suffixes",
        ".json",
        "\"if\": -1e3 true //tail",
        "string:0-4 number:7-8 keyword:11-15 comment:16-22",
      ),
      (
        "JSON key, number, truth words and value",
        "JsOn",
        "{\"a\\\"b\" \t: -1.2e+3, \"v\": \"x\", \"x\": [true,false,null]}",
        "jsonKey:1-7 number:11-18 jsonKey:20-23 string:25-28 jsonKey:30-33 keyword:36-40 keyword:41-46 keyword:47-51",
      ),
      (
        "JSON comments are not special",
        "json",
        "// true #false --null 'foo' ",
        "keyword:3-7 keyword:9-14 number:15-17 keyword:17-21",
      ),
      (
        "JSON incomplete numbers and word boundaries",
        "json",
        "- -.eE+- ١٢ truex xfalse FALSE _null2true",
        "number:0-1 number:2-8 number:9-11 keyword:32-36 number:36-37 keyword:37-41",
      ),
      (
        "JSON spans may cross LF and end at an escaped tail",
        "json",
        "\"a\nok\"\n:\t\"not closed\\",
        "jsonKey:0-6 string:9-21",
      ),
      (
        "Kotlin whitespace before JSON colon",
        "json",
        "\"\"\u001c:\u00a0\"x\"\u00a0:\t\"y\"\u3000:\t\"z\"\u0085:\t\"w\"\ufeff:",
        "jsonKey:0-2 jsonKey:5-8 jsonKey:11-14 string:17-20 string:23-26",
      ),
      (
        "Markdown heading, fence, quote, bullets and CRLF",
        "MaRkDoWn",
        " # H\r\n  ```rs\nfun()\n  ```\n > quote\r\n - a\n\t* b\n+ c\n",
        "keyword:0-5 comment:6-13 comment:20-25 type:26-35 keyword:36-39 keyword:41-44 keyword:46-48",
      ),
      (
        "Markdown syntax is line based, not fence state",
        "md",
        "```\n#inside\n>line\n+ item\n```trailing\n ##\r#inline",
        "comment:0-3 keyword:4-11 type:12-17 keyword:18-20 comment:25-36 keyword:37-48",
      ),
      (
        "Markdown exact prefixes and whitespace",
        "MD",
        "\u001c+ a\n\u3000- b\n\u00a0* c\n\ufeff#not\n\u0085>not\n- \n-\n*\t\n``",
        "keyword:0-3 keyword:5-8 keyword:10-13 keyword:27-29",
      ),
      ("Markdown entirely blank and final newline", "md", " \t\n\r\n\n", ""),
      (
        "Unknown extension including whitespace stays general",
        " markdown ",
        "# if\n> type\ntrue",
        "keyword:2-4 keyword:7-11 keyword:12-16",
      ),
      (
        "Hash shebang and slash comments in shell",
        "sh",
        "#!/bin/env\nsudo echo 'x' # tail\n// next",
        "comment:0-10 keyword:11-15 keyword:16-20 string:21-24 comment:25-31 comment:32-39",
      ),
      (
        "NUL and unmatched surrogate units are preserved",
        "json",
        "\u0000true\ud800false\udc00\"🧩\":-",
        "keyword:1-5 keyword:6-11 jsonKey:12-16 number:17-18",
      ),
      (
        "uppercase aliases by Unicode case mapping",
        "MARKDOWN",
        "#test",
        "keyword:0-5",
      ),
    ];

const v046Keywords =
    'if else for while do break continue return try catch '
    'finally throw throws new this super class interface enum val '
    'var fun def import from as package public private protected '
    'internal override open abstract final const let function async await '
    'yield export default struct impl trait fn pub mut use '
    'type module select where insert update delete and or not '
    'in is null nil true false None True False self '
    'echo exit case esac fi then sudo apt npm pip '
    'git cd ls mkdir rm cp mv';
const v046Types =
    'Int Long Float Double String Boolean Char Byte Short Array '
    'List Map Set Unit Any void int long float double '
    'char boolean bool str list dict tuple set number string '
    'any unknown never object i32 i64 u32 u64 f32 f64 '
    'usize isize';
