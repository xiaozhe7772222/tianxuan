import assert from 'node:assert/strict';
import { kotlin, lines, pinned } from './kotlin-offline.mjs';
import { domain } from './message-source.mjs';
const [root,lib]=process.argv.slice(2);
assert(root && lib && process.argv.length===4,
  'usage: node tools/no-media-identity-fixture.mjs PATH_TO_V0_46_0 GRADLE_9_5_0_LIB');
const assembler=pinned(root,'session/ApiContextAssembler','3c09686dd9ab654b5ae4347c2823124d88d1c2ac');
const image=pinned(root,'ImagePayloadCompressor','6c331fcc77bf516b3b4f08b364b1ce0d194064b0');
const call=lines(assembler,219,219);
assert.equal(call.trim(),'msgs = ImagePayloadCompressor.downscaleHarness(msgs)');

// Only the original list function. A tripwire replaces the referenced image
// dependency. If any reference reaches it the entire comparison fails.
const pure=[
  domain(root).src,lines(image,15,15),lines(image,21,31),
  'private fun downscaleDataUrl(url:String):String=error("unexpected image visit")',
  '}',
  'fun identity(before:List<HarnessMessage>){',
  'val saved=before.toList()',
  'var msgs=before',
  call,
  'check(msgs===before && msgs.size==saved.size)',
  'for(i in saved.indices)check(msgs[i]===saved[i])',
  '}',
].join('\n');
const cases=String.raw`
fun main(){
    check(Runtime.version().feature()==21)
    val rows=listOf<HarnessMessage>(
        UserMessage("u",1,"x"), AssistantText("a",2,"y"),
        ToolCall("c",3,HarnessTool.READ,buildJsonObject{}), ToolResult("t",4,"c",true,"r"),
        CapabilityEvent("e",5,CapabilityEvent.Kind.SKILL,"k"),
        SkillSuggestion("s",6,"","","",""),
        ModelSwitchEvent("m",7,toLabel="n",toContextTokens=128)
    )
    println("types\t"+rows.joinToString("\t"){it.serialType()})
    var width=1
    for(length in 0..3){
        var verified=0
        var positions=0
        repeat(width){index->
            var cursor=index
            // Use a fresh list even for zero rows to check reference
            // identity rather than equality of canonical empty lists.
            val input=ArrayList<HarnessMessage>()
            repeat(length){
                input.add(rows[cursor%rows.size])
                cursor/=rows.size
            }
            check(cursor==0)
            identity(input)
            verified++
            positions+=input.size
        }
        println(listOf("length",length,verified,positions).joinToString("\t"))
        width*=rows.size
    }
}
`;
const output=kotlin(lib,pure+'\n'+cases);
assert(output.endsWith('length\t3\t343\t1029\n'));
process.stdout.write(output);
