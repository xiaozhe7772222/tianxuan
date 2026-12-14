import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { lines,kotlin,pinned } from './kotlin-offline.mjs';

const [root,lib,flag]=process.argv.slice(2);
assert(root && lib && (!flag || flag==='--rust-table'),
  'usage: node tools/dynamic-fixture.mjs PATH_TO_V0_46_0 GRADLE_9_5_0_LIB [--rust-table]');
const policy=pinned(root,'ContextWindowPolicy','74699144a22016b363ffcd11bd8f8a1ad9803a1e');
const method=lines(policy,1044,1070);
const patterns=[...method.matchAll(/Regex\(""".*?"""(?:, RegexOption\.IGNORE_CASE)?\)/g)].map(m=>m[0]);
assert.equal(patterns.length,5);

// Keep the original entry point for all synthetic examples and Cartesian
// products. The exhaustive single-code-point pass reuses only its clock
// pattern (same two word boundaries) to avoid repeated Regex construction.
const main=String.raw`
fun main(){
    check(Runtime.version().feature()==21)
    val nonspacing=(0..0x10ffff).filter { Character.getType(it)==Character.NON_SPACING_MARK.toInt() }
    println("nonspacing\t"+nonspacing.joinToString(","))
    val examples=listOf("2099/91-72","1:23:45","1801234567890","2039年9月2日","电量: 83%")
    val labels=detectDynamicSystemPromptPatterns(examples.joinToString(" "))
    check(labels.size==5 && labels.toSet().size==5)
    println("labels\t"+labels.joinToString("\t"))
    fun mask(s:String):Int{
        val found=detectDynamicSystemPromptPatterns(s)
        check(found==labels.filter{it in found})
        return labels.indices.sumOf{if(labels[it] in found) 1 shl it else 0}
    }
    fun digest()=java.security.MessageDigest.getInstance("SHA-256")
    fun java.security.MessageDigest.hex()=java.util.HexFormat.of().formatHex(this.digest())
    val boundary=digest()
    val alphabet="battery电量".toList().distinct()
    val matcher=alphabet.map{Regex(Regex.escape(it.toString()),RegexOption.IGNORE_CASE)}
    val members=alphabet.map{mutableListOf<Int>()}
    val counts=IntArray(5)
    var start=0; var last=-1
    for (n in 0..0x10ffff) {
        val c=String(Character.toChars(n))
        val matches=booleanArrayOf(clock.containsMatchIn(c+"11:22"),clock.containsMatchIn("11:22"+c),
            clock.containsMatchIn("a"+c+"11:22"),clock.containsMatchIn(c+"\u0300"+"11:22"),
            clock.containsMatchIn("a"+c+"\u0300"+"11:22"))
        var bits=0
        for(i in matches.indices) if(matches[i]){bits=bits or (1 shl i);counts[i]++}
        if (last!=bits) {
            if (last>=0) println(listOf("word-run",start,n-1,last).joinToString("\t"))
            start=n; last=bits
        }
        boundary.update(bits.toByte())
        for (i in matcher.indices) if(matcher[i].matches(c)) members[i].add(n)
    }
    println(listOf("word-run",start,0x10ffff,last).joinToString("\t"))
    println(listOf("word",0x110000,counts.joinToString(","),boundary.hex()).joinToString("\t"))
    for (i in matcher.indices) println(listOf("fold",alphabet[i].code,members[i].joinToString(",")).joinToString("\t"))

    fun units(s:String)=s.map { it.code.toString(16).padStart(4,'0') }.joinToString("").ifEmpty { "-" }
    val samples=listOf("","\u0000"," \t\n\r\u00a0\u2003\u3000","opaque","2026","1999-01-02",
        "20xx-01-02","2026/10/01","002026-10-01","19:59","3:5","1:02:3x","1:23:45x",
        "xx01:20:30","4:567","2025-10-01T08:45:59Z","170000000","1900000000","1500000000",
        "32026年9月1日X","0000年0月0日","二〇二六年九月五日","电量: 0%","BATTERY: 000%",
        "battery charge is 0 %","电量\n3%","电量\r3%","electric: 25%","电量1% 17:02 battery2%",
        "battery坏%3%","battery9".repeat(2)+"%","a\u0300"+"12:00","中\u0300"+"12:00",
        "a\u0300\u0300"+"12:00","_\u0300"+"12:00","12:00\u0300","12:00\u20dd",
        "a\uDB40\uDD00"+"12:00","12:00\uDB40\uDD00","\uD840\uDC00\u0300"+"12:00",
        "\ud800"+"12:00","12:00"+"\udc00","battery"+"\ud800".repeat(20)+"3%",
        "a\u0300".repeat(5)+" 2026/09/05","battery" + "😀".repeat(20)+"123%",
        "battery" + "😀".repeat(21)+"1%")
    for((i,s) in samples.withIndex()) println(listOf("sample",i,units(s),mask(s)).joinToString("\t"))
    fun permute(chosen:List<Int>){
        val text=chosen.joinToString(" "){examples[it]}
        for (copies in 1..2){
            val input=List(copies){text}.joinToString(" ")
            println(listOf("order",chosen.joinToString(",").ifEmpty{"-"},copies,mask(input)).joinToString("\t"))
        }
        for(i in examples.indices) if(i !in chosen) permute(chosen+i)
    }
    for((i,s) in examples.withIndex()) println(listOf("example",i,units(s)).joinToString("\t"))
    permute(emptyList())

    val axes=linkedMapOf(
        "year" to listOf("","19","1900","2000","2123","0000","2999","20０４","02001"),
        "separator" to listOf("-","/",".","","—"," "),
        "part" to listOf("","0","9","01","99","003","１２"),
        "nian" to listOf("年"), "yue" to listOf("月"),"ri" to listOf("日","号",""),
        "colon" to listOf(":","：",".",""),
        "seconds" to listOf("",":",":5",":00",":000",":00z",":０１"),
        "edge" to listOf("","_","0","A","é","中","９","١","😀","\u0300","a\u0300","中\u0300","-"," "),
        "anchor" to examples,
        "start" to listOf("00","15","16","17","18","19","20","１7"),
        "zeros" to (0..15).map{"0".repeat(it)},
        "case" to (0..127).map{bits->"battery".mapIndexed { i,c->
            if(bits and (1 shl i)==0)c else c.uppercaseChar()}.joinToString("")},
        "marker" to listOf("电量","battery","BaTtERy","battéry","电 量","BATTERＹ"),
        "gap" to listOf("","\n","\r","\r\n","\u2028","\u2029","\u0085","😀".repeat(10)+"\n")+
           listOf("x","😀","9").flatMap{ch->(17..24).map{ch.repeat(it)}},
        "percent" to listOf("","%","1%","00%","123%","2345%","1 %","1％","１%","1%\n2%","%0%","-1%")
    )
    for((key,values) in axes) println(listOf("axis",key,values.joinToString(","){units(it)}).joinToString("\t"))
    fun matrix(name:String,vararg keys:String){
        val expected=StringBuilder()
        val hash=digest()
        fun visit(i:Int,s:String){
            if(i==keys.size){
                val value=mask(s)
                hash.update(value.toByte())
                expected.append(value.toString(32))
            }
            else for(part in axes.getValue(keys[i]))visit(i+1,s+part)
        }
        visit(0,"")
        println(listOf("matrix",name,keys.joinToString(","),expected.length,hash.hex(),
            expected.count{it=='0'}).joinToString("\t"))
        expected.chunked(128).forEachIndexed { index,chunk ->
            println(listOf("expected",name,index*128,chunk).joinToString("\t"))
        }
    }
    matrix("dates","year","separator","part","separator","part")
    matrix("times","part","colon","part","seconds")
    matrix("zh","year","nian","part","yue","part","ri")
    matrix("epoch","edge","start","zeros","edge")
    matrix("boundaries","edge","anchor","edge")
    matrix("capitalization","case","percent")
    matrix("gaps","marker","gap","percent")
}
`;
const result=kotlin(lib,[method,'private val clock='+patterns[1],main].join('\n'));
const [data,...rows]=result.split('\n');
assert(data.startsWith('nonspacing\t'));
const ranges=[];
for(const n of data.slice('nonspacing\t'.length).split(',').map(Number)){
  const prev=ranges.at(-1);
  if(prev && prev[1]+1===n) prev[1]=n;
  else ranges.push([n,n]);
}
const hex=n=>'0x'+n.toString(16).padStart(4,'0');
const table=['// Generated by tools/dynamic-fixture.mjs --rust-table on OpenJDK 21.',
  '// Character.NON_SPACING_MARK across 0..=0x10ffff, inclusive ranges.',
  'pub(super) const NONSPACING: &[(u32, u32)] = &[',
  ...ranges.map(([lo,hi])=>'    ('+hex(lo)+', '+hex(hi)+'),'),'];',''].join('\n');
if(flag==='--rust-table') process.stdout.write(table);
else{
  assert.equal(readFileSync(new URL('../src/context/jvm_nonspacing.rs',import.meta.url),'utf8'),table);
  assert.equal(rows.filter(r=>r.startsWith('order\t')).length,652);
  assert.equal(rows.filter(r=>r.startsWith('matrix\t')).length,7);
  process.stdout.write(rows.join('\n'));
}
