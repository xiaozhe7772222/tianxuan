// The source-line IDs refer to the function name, not the @Test annotation.
// The generator, expected output, and Rust suite are separate evidence.
export const evidence = [
  // step, generator stem, fixture stem, cargo integration test, original cases
  [23,'message-text','message-text','message_text',[11]],
  [25,'window','model-window','context',[326,333,556,565]],
  [26,'token','tokens','tokens',[61]],
  [27,'schema','tool-schema-audit','schema',[873]],
  [28,'folding','folding','folding',[611,626,673,699,709,723,733]],
  [29,'boundary','boundary','boundary',[23,38,51,178,196,218,247,346,384,407,443,462,575,638]],
  [30,'compact','compact','compact',[136]],
  [31,'stale','stale','stale',[487,534,791]],
  [32,'pre-fold','pre-fold','pre_fold',[]],
  [33,'prompt','prompt','prompt',[73,86]],
  [34,'giant','giant','giant',[106]],
  [35,'byte','byte','byte',[]],
  [36,'harness-limit','harness-limit','harness_limit',[746,763,777]],
  [37,'api-limit','api-limit','api_limit',[]],
  [38,'signals','signals','signals',[]],
  [39,'summary','summary','summary',[266]],
  [40,'usage','usage','usage',[150,290,837]],
  [41,'dynamic','dynamic','dynamic',[]],
].map(([step,script,fixture,test,cases])=>({
  step,script:'tools/'+script+'-fixture.mjs',fixture:'tests/fixtures/'+fixture+'.tsv',
  test:'tests/'+test+'.rs',cases,
}));
