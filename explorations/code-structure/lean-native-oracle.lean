import Lean

/- Parse source using Lean v4.36.0 without elaborating it or loading its imports.
   Original leaf positions preserve the source’s UTF-8 byte offsets. -/

open Lean

private def originalRange : SourceInfo → Json
  | .original _ start _ finish => toJson #[start.byteIdx, finish.byteIdx]
  | _ => Json.null

private partial def syntaxJson : Syntax → Json
  | .missing => Json.mkObj [("type", toJson "missing")]
  | .node _ kind children => Json.mkObj [
      ("type", toJson "node"),
      ("kind", toJson kind.toString),
      ("children", Json.arr (children.map syntaxJson))]
  | .atom info value => Json.mkObj [
      ("type", toJson "atom"), ("text", toJson value), ("span", originalRange info)]
  | .ident info raw _ _ => Json.mkObj [
      ("type", toJson "ident"), ("text", toJson raw.toString), ("span", originalRange info)]

private def rejectMessages (messages : MessageLog) : IO Unit := do
  if messages.hasUnreported then
    messages.forM fun message => do
      IO.eprintln (← message.toString)
    throw (IO.userError "native Lean header parser rejected input")

-- Lean marks initializer setup unsafe. Only the release’s fixed Init module is loaded.
private unsafe def fixtureEnvironment : IO Environment := do
  initSearchPath (← getBuildDir)
  enableInitializersExecution
  importModules #[{ module := `Init }] {} (loadExts := true)

private def headerPrefix (filename : String) : IO Json := do
  let source ← IO.FS.readFile filename
  let input := Parser.mkInputContext source filename (normalizeLineEndings := false)
  let (header, state, messages) ← Parser.parseHeader input
  return Json.mkObj [
    ("file", toJson filename),
    ("bytes", toJson source.rawEndPos.byteIdx),
    ("rejected", toJson messages.hasUnreported),
    ("bodyOffset", toJson state.pos.byteIdx),
    ("header", syntaxJson header.raw)]

unsafe def main (args : List String) : IO Unit := do
  if let "header-corpus" :: files := args then
    if files.isEmpty then
      throw (IO.userError "expected at least one header corpus path")
    for filename in files do
      IO.println (← headerPrefix filename).compress
    return
  let [mode, filename] := args
    | throw (IO.userError "expected: header|module filename with stdin, or header-corpus paths")
  if mode == "keywords" then
    let env ← fixtureEnvironment
    IO.println (toJson (Parser.getTokenTable env).values).compress
    return
  let source ← (← IO.getStdin).readToEnd
  let input := Parser.mkInputContext source filename (normalizeLineEndings := false)
  let (header, state, messages) ← Parser.parseHeader input
  rejectMessages messages
  let commands ← match mode with
    | "header" => do
      unless state.pos.byteIdx == source.rawEndPos.byteIdx do
        throw (IO.userError "header mode refuses a non-header suffix")
      pure #[]
    | "module" => do
      -- Load the pinned standard notation table, independently of the input's imports.
      let env ← fixtureEnvironment
      Parser.testParseModuleAux env input state messages #[]
    | _ => throw (IO.userError "unknown parser mode")
  let result := Json.mkObj [
    ("mode", toJson mode),
    ("bytes", toJson source.rawEndPos.byteIdx),
    ("header", syntaxJson header.raw),
    ("commands", Json.arr (commands.map syntaxJson))]
  IO.println result.compress
