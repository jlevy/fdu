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

private partial def writtenIdentifiers : Syntax → Array (String × Nat × Nat)
  | .ident (.original _ start _ finish) raw _ _ => #[(raw.toString, start.byteIdx, finish.byteIdx)]
  | .node _ _ children => children.foldl (fun found child => found ++ writtenIdentifiers child) #[]
  | _ => #[]

private def directDeclarations (commands : Array Syntax) (bytes : Nat) : Except String (Array Json) := do
  let some lastCommand := commands.back? | throw "missing end-of-input command"
  let .atom (.original _ first _ last) _ := lastCommand.getArg 0
    | throw "missing original end-of-input token"
  unless lastCommand.getKind == ``Parser.Command.eoi && first.byteIdx == bytes && last.byteIdx == bytes do
    throw "incomplete source"
  let mut scopes : Array (Bool × Option String) := #[]
  let mut records := #[]
  for command in commands do
    let kind := command.getKind
    if kind == ``Parser.Command.namespace || kind == ``Parser.Command.section || kind == ``Parser.Command.end then
      let some labelNode := command.getArgs.back? | throw "scope command has no label slot"
      let label ← match writtenIdentifiers labelNode with
        | #[] => pure none
        | #[(label, _, _)] => pure (some label)
        | _ => throw "ambiguous scope label"
      if kind == ``Parser.Command.end then
        let some (_, openLabel) := scopes.back? | throw "scope end without opener"
        unless openLabel == label do throw "scope end differs from opener"
        scopes := scopes.pop
      else
        let namespaceScope := kind == ``Parser.Command.namespace
        if namespaceScope && label.isNone then throw "namespace has no original label"
        scopes := scopes.push (namespaceScope, label)
    else if kind == ``Parser.Command.declaration then
      let authored := command.getArgs.filter fun child =>
        child.getKind == ``Parser.Command.definition || child.getKind == ``Parser.Command.theorem
      if authored.isEmpty then continue
      let #[declaration] := authored | throw "ambiguous direct declaration"
      let #[nameSlot] := declaration.getArgs.filter (·.getKind == ``Parser.Command.declId)
        | throw "declaration has no unique identifier slot"
      let #[(name, start, finish)] := writtenIdentifiers (nameSlot.getArg 0)
        | throw "declaration has no unique original name"
      unless start < finish && finish ≤ bytes do throw "declaration name falls outside source"
      let namespaces := scopes.toList.filterMap (fun (named, label) => if named then label else none)
      let writtenKind := if declaration.getKind == ``Parser.Command.definition then "definition" else "theorem"
      records := records.push <| Json.mkObj [
        ("kind", toJson writtenKind), ("name", toJson name),
        ("name_span", toJson #[start, finish]), ("written_namespace", toJson namespaces),
        ("written_qualified_name", toJson (String.intercalate "." (namespaces ++ [name])))]
  -- A release source can use an unnamed public section through EOF.
  unless scopes.all (fun (namespaceScope, label) => !namespaceScope && label.isNone) do
    throw "named scope opener without end"
  return records

private def declarationCommands (env : Environment) (input : Parser.InputContext)
    (headerState : Parser.ModuleParserState) (headerMessages : MessageLog) : IO (Array Syntax) := do
  let mut state := headerState
  let mut messages := headerMessages
  let mut commands := #[]
  repeat
    let (command, next, emitted) := Parser.parseCommand input { env, options := {} } state messages
    if emitted.hasUnreported then
      let some message := emitted.toList.head? | throw (IO.userError "native Lean parser rejected input")
      throw (IO.userError (← message.toString))
    commands := commands.push command
    if Parser.isTerminalCommand command then return commands
    unless state.pos.byteIdx < next.pos.byteIdx do throw (IO.userError "native Lean parser did not advance")
    state := next
    messages := emitted

private def declarationFile (env : Environment) (filename : String) : IO Json := do
  let source ← IO.FS.readFile filename
  let input := Parser.mkInputContext source filename (normalizeLineEndings := false)
  let (_, state, messages) ← Parser.parseHeader input
  if messages.hasUnreported then throw (IO.userError "native Lean header rejected input")
  let commands ← declarationCommands env input state messages
  let bytes := source.rawEndPos.byteIdx
  let records ← match directDeclarations commands bytes with
    | .ok records => pure records
    | .error reason => throw (IO.userError reason)
  return Json.mkObj [("file", toJson filename), ("bytes", toJson bytes), ("status", toJson "accepted"),
    ("declarations", toJson records)]

unsafe def main (args : List String) : IO Unit := do
  if let "declaration-corpus" :: files := args then
    if files.isEmpty then throw (IO.userError "expected at least one declaration corpus path")
    let env ← fixtureEnvironment
    for filename in files do
      let result ← try declarationFile env filename catch error =>
        pure <| Json.mkObj [("file", toJson filename), ("status", toJson "unavailable"),
          ("diagnostic", toJson error.toString), ("declarations", Json.arr #[])]
      IO.println result.compress
    return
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
