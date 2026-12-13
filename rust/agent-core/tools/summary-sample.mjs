// Synthetic message vectors only. Parameter values are never executed.
export const summarySamples=String.raw`
fun samples():List<HarnessMessage>{
    fun call(time:Long,args:String,name:String?=null,tool:HarnessTool=HarnessTool.BASE)=
        ToolCall("c",time,tool,Json.parseToJsonElement(args).jsonObject,rawToolName=name)
    return buildList {
        add(UserMessage("u",0,"initial\n必须保持格式"))
        add(AssistantText("a",1,"must use /workspace/fixture.txt"))
        add(call(2,"""{"path":"fixture:path","command":"fixture:label"}"""))
        add(ToolResult("r",3,"c",true,"ok\nline"))
        add(ToolResult("f",4,"c",false,"error\r\nfailed"))
        add(ToolResult("x",5,"missing",false,"not found"))
        add(UserMessage("u2",6,"after\r\nchange"))
        add(AssistantText("a2",7,"decısıon ![a](data:image/x)done"))
        add(SkillSuggestion("s",8,"skip","none","ui","must not be included"))
        add(UserMessage("u3",9," \t"))
        add(AssistantText("a3",10,"\n \t"))
        add(call(11,"""{"command":null,"path":"fixture:other"}"""," custom "))
        add(call(12,"""{"command":"","path":"fixture:other"}""",""))
        add(call(13,"""{"command":{},"path":1}"""))
        add(call(14,"""{"command":null,"path":[]}"""))
        add(call(15,"""{"command":"fixture:first","path":{}}""","read"))
        add(call(16,"""{"command":false,"path":true}"""))
        add(call(17,"""{"command":1.20e+03}"""))
        add(call(18,"{}","write"))
        add(ToolResult("cut",19,"c",true,"a".repeat(159)+"😀"+"b".repeat(690)))
        add(ToolResult("old",20,"c",false,"e".repeat(240)))
        add(ToolResult("big",21,"c",true,"t".repeat(961)))
        add(UserMessage("split",22,"x".repeat(239)+"😀"+"y".repeat(78)+"😀end"))
        add(AssistantText("as",23,"x".repeat(599)+"😀end"))
        add(ToolCall("c",24,HarnessTool.READ,buildJsonObject {put("command","x".repeat(479)+"😀")}))
        add(ToolResult("fail",25,"c",false,"x".repeat(479)+"😀"+"y".repeat(238)+"😀end"))
        add(ToolResult("file",26,"c",true,"sample-row\n".repeat(120)))
        add(UserMessage("big-user",27,"z".repeat(330)))
        add(AssistantText("binary",28,"{\"b64_json\":\"must hide\"}"))
        add(call(29,"""{"path":"fixture:first\nsecond"}""","read"))
        add(ToolResult("last",30,"unrelated",true,""))
        add(call(31,"""{"path":"fixture:read"}""",tool=HarnessTool.READ))
        for (i in 0..29) add(UserMessage("u-$i",100L+i,"必须 use /workspace/mock-$i"))
        for (i in 0..29) add(ToolResult("f-$i",200L+i,"c",false,"failure\n$i"))
    }
}
`;
