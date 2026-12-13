// Synthetic DTO literals shared by the stale-result and pre-fold oracles.
export const staleSample = String.raw`
    val policy = ContextWindowPolicy
    check(policy.KEEP_RECENT_TOOL_RESULTS == 4)
    val empty = buildJsonObject {}
    val withPath = buildJsonObject { put("path","fixture:opaque") }
    val sample = listOf(
        UserMessage("u",0,"question"), AssistantText("a",1,"answer"),
        ToolCall("c",2,HarnessTool.READ,withPath),
        ToolResult("r",3,"c",true,"x".repeat(241)),
        ToolResult("s",4,"c",false,"y".repeat(801)),
        ToolResult("r",5,"missing",false,"z".repeat(250)),
        ToolCall("c",6,HarnessTool.MCP,empty,rawToolName=" WRITE "),
        SkillSuggestion("ui",7,"skip","none","ui","not a request"),
        ToolCall("d",8,HarnessTool.READ,empty,rawToolName=""),
        ToolResult("quote\"\n☁",9,"d",true,"z".repeat(241)),
        ToolResult("t",10,"c",true,"a".repeat(159)+"😀"+"b".repeat(80)),
        ToolResult("v",11,"c",true,"a".repeat(200)),
        ToolResult("w",12,"c",true,"a".repeat(201)),
        ToolResult("x",13,"c",true,"a".repeat(800)),
        ToolResult("y",14,"c",false,"a".repeat(240)),
        ToolResult("z",15,"c",true,"abc\r\n".repeat(200)),
        ToolCall("e",16,HarnessTool.BASE,empty),
        ToolResult("z1",17,"e",true,"b".repeat(400)),
        ToolResult("z2",18,"e",true,"b".repeat(401)),
        ToolResult("z3",19,"e",true,"b".repeat(700)),
        ToolResult("z4",20,"e",true,"b".repeat(701)),
        ToolResult("z5",21,"e",true,"b".repeat(702)),
        ToolResult("z6",22,"e",true,"b".repeat(703)),
        ToolResult("z7",23,"e",true,"b".repeat(704)),
        ToolResult("z8",24,"e",true,"b".repeat(705))
    )
`;
