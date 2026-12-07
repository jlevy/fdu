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

private structure DeclarationSource where
  original : String
  normalized : FileMap
  -- Normalized offsets of the CR bytes removed from CRLF pairs, in source order.
  deletedCR : Array Nat

private def declarationSource (original : String) (normalized : FileMap) :
    Except String DeclarationSource := do
  let mut deletedCR := #[]
  let mut originalPos : String.Pos.Raw := 0
  let mut normalizedPos : String.Pos.Raw := 0
  let mut line := 1
  unless normalized.positions[0]? == some 0 do throw "invalid normalized source map"
  while !originalPos.atEnd original do
    let char := originalPos.get original
    let next := originalPos.next original
    if char == '\r' && !next.atEnd original && next.get original == '\n' then
      deletedCR := deletedCR.push normalizedPos.byteIdx
    else
      unless !normalizedPos.atEnd normalized.source &&
          normalizedPos.get normalized.source == char do
        throw "normalized source differs from original source"
      normalizedPos := normalizedPos.next normalized.source
      if char == '\n' then
        unless normalized.positions[line]? == some normalizedPos do
          throw "invalid normalized source map"
        line := line + 1
    originalPos := next
  unless normalizedPos.atEnd normalized.source &&
      normalized.positions[line]? == some normalizedPos &&
      normalized.positions.size == line + 1 do
    throw "incomplete normalized source map"
  return { original, normalized, deletedCR }

private def originalDeclarationPosition (source : DeclarationSource) (pos : String.Pos.Raw) :
    Except String String.Pos.Raw := do
  unless String.Pos.Raw.isValid source.normalized.source pos do
    throw "invalid normalized declaration position"
  -- Strict lower bound preserves the boundary *before* a normalized LF: it maps
  -- to the CR, not between the original CR and LF. LF-only sources take no steps.
  let mut lower := 0
  let mut upper := source.deletedCR.size
  while lower < upper do
    let middle := lower + (upper - lower) / 2
    if source.deletedCR[middle]! < pos.byteIdx then
      lower := middle + 1
    else
      upper := middle
  let mapped : String.Pos.Raw := ⟨pos.byteIdx + lower⟩
  unless String.Pos.Raw.isValid source.original mapped do
    throw "invalid original declaration position"
  return mapped

private def originalDeclarationSlice (source : DeclarationSource)
    (first last : String.Pos.Raw) : Except String (String × Nat × Nat) := do
  unless first < last do throw "empty or reversed declaration range"
  let start ← originalDeclarationPosition source first
  let finish ← originalDeclarationPosition source last
  unless start < finish do throw "empty or reversed original declaration range"
  let written := start.extract source.original finish
  let normalized := first.extract source.normalized.source last
  unless written.crlfToLf == normalized do throw "declaration range differs from original source"
  return (written, start.byteIdx, finish.byteIdx)

private partial def scopeIdentifiers : Syntax → Array (String × Name × String.Pos.Raw × String.Pos.Raw)
  | .ident (.original _ start _ finish) raw name _ => #[(raw.toString, name, start, finish)]
  | .node _ _ children => children.foldl (fun found child => found ++ scopeIdentifiers child) #[]
  | _ => #[]

private structure DeclarationScope where
  header : String
  writtenNamespace : Option String := none
  continuesNamespace : Bool := false

private def writtenScopeParts (source : DeclarationSource) (raw : String) (name : Name)
    (start finish : String.Pos.Raw) : Except String (Array (String × String)) := do
  let (original, _, _) ← originalDeclarationSlice source start finish
  unless original.crlfToLf == raw do throw "scope token differs from normalized source"
  -- Match semantic Name components as Lean's elaborator does. Consume their exact
  -- raw spellings so quoted dots and a partially closed namespace keep source text.
  let mut rest := raw.toList
  let mut writtenPrefix := ""
  let mut parts := #[]
  for component in name.components do
    let .str .anonymous header := component | throw "invalid scope name component"
    let spelling := if rest.head? == some '«' then ['«'] ++ header.toList ++ ['»'] else header.toList
    unless spelling.isPrefixOf rest do throw "scope name differs from original spelling"
    rest := rest.drop spelling.length
    writtenPrefix := writtenPrefix ++ (if parts.isEmpty then "" else ".") ++ String.ofList spelling
    -- Match normalized semantic components, but retain each full original-byte
    -- prefix. A quoted component can contain CRLF, including before a partial end.
    let (originalPrefix, _, _) ← originalDeclarationSlice source start
      ⟨start.byteIdx + writtenPrefix.utf8ByteSize⟩
    parts := parts.push (header, originalPrefix)
    if parts.size < name.getNumParts then
      unless rest.head? == some '.' do throw "scope name has no original separator"
      rest := rest.drop 1
  unless rest.isEmpty && !parts.isEmpty do throw "incomplete original scope name"
  return parts

private def closeDeclarationScope (scopes : Array DeclarationScope)
    (label : Option (String × Name × String.Pos.Raw × String.Pos.Raw)) :
    Except String (Array DeclarationScope) := do
  let some innermost := scopes.back? | throw "scope end without opener"
  let count ← match label with
    | none => do
      unless innermost.header == "" do throw "scope end requires its name"
      pure 1
    | some (_, name, _, _) => do
      let count := name.getNumParts
      unless 0 < count && count ≤ scopes.size do throw "scope end has too many components"
      -- An unnamed section blocks a qualified end from reaching its outer scopes.
      let closing := (scopes.toList.drop (scopes.size - count)).foldl (fun scopeName scope =>
        if scope.header == "" then Name.anonymous else Name.str scopeName scope.header) Name.anonymous
      unless closing == name do throw "scope end differs from opener"
      pure count
  return scopes.extract 0 (scopes.size - count)

private def directDeclarations (commands : Array Syntax) (source : DeclarationSource) :
    Except String (Array Json) := do
  let some lastCommand := commands.back? | throw "missing end-of-input command"
  let .atom (.original _ first _ last) _ := lastCommand.getArg 0
    | throw "missing original end-of-input token"
  let bytes := source.normalized.source.utf8ByteSize
  unless lastCommand.getKind == ``Parser.Command.eoi && first.byteIdx == bytes && last.byteIdx == bytes do
    throw "incomplete source"
  unless (← originalDeclarationPosition source last).byteIdx == source.original.utf8ByteSize do
    throw "incomplete original source"
  let mut scopes : Array DeclarationScope := #[]
  let mut records := #[]
  for command in commands do
    let kind := command.getKind
    if kind == ``Parser.Command.namespace || kind == ``Parser.Command.section || kind == ``Parser.Command.end then
      let some labelNode := command.getArgs.back? | throw "scope command has no label slot"
      let label ← match scopeIdentifiers labelNode with
        | #[] => pure none
        | #[label] => pure (some label)
        | _ => throw "ambiguous scope label"
      if kind == ``Parser.Command.end then
        scopes ← closeDeclarationScope scopes label
      else
        let namespaceScope := kind == ``Parser.Command.namespace
        if let some (raw, name, start, finish) := label then
          let parts ← writtenScopeParts source raw name start finish
          for index in [:parts.size] do
            let (header, writtenPrefix) := parts[index]!
            scopes := scopes.push {
              header, writtenNamespace := if namespaceScope then some writtenPrefix else none,
              continuesNamespace := namespaceScope && index > 0 }
        else
          if namespaceScope then throw "namespace has no original label"
          scopes := scopes.push { header := "" }
    else if kind == ``Parser.Command.declaration then
      let authored := command.getArgs.filter fun child =>
        child.getKind == ``Parser.Command.definition || child.getKind == ``Parser.Command.theorem
      if authored.isEmpty then continue
      let #[declaration] := authored | throw "ambiguous direct declaration"
      let #[nameSlot] := declaration.getArgs.filter (·.getKind == ``Parser.Command.declId)
        | throw "declaration has no unique identifier slot"
      let #[(raw, first, last)] := writtenIdentifiers (nameSlot.getArg 0)
        | throw "declaration has no unique original name"
      let (name, start, finish) ← originalDeclarationSlice source ⟨first⟩ ⟨last⟩
      unless name.crlfToLf == raw do throw "declaration token differs from normalized source"
      let mut namespaces : Array String := #[]
      for scope in scopes do
        if let some written := scope.writtenNamespace then
          if scope.continuesNamespace then
            namespaces := namespaces.pop.push written
          else
            namespaces := namespaces.push written
      let writtenKind := if declaration.getKind == ``Parser.Command.definition then "definition" else "theorem"
      records := records.push <| Json.mkObj [
        ("kind", toJson writtenKind), ("name", toJson name),
        ("name_span", toJson #[start, finish]), ("written_namespace", toJson namespaces),
        ("written_qualified_name", toJson (String.intercalate "." (namespaces.toList ++ [name])))]
  -- Lean closes every remaining namespace and section, named or unnamed, at EOF.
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
  -- Match the official frontend's CRLF normalization without exposing its
  -- normalized spelling or offsets as facts about the original file.
  let input := Parser.mkInputContext source filename
  let maps ← match declarationSource source input.fileMap with
    | .ok maps => pure maps
    | .error reason => throw (IO.userError reason)
  let (_, state, messages) ← Parser.parseHeader input
  if messages.hasUnreported then throw (IO.userError "native Lean header rejected input")
  let commands ← declarationCommands env input state messages
  let bytes := source.rawEndPos.byteIdx
  let records ← match directDeclarations commands maps with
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
