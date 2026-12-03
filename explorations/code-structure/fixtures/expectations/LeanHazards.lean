-- Nested comments, strings, named notation, attributes, and apostrophe names.
namespace Lexical

/- def FakeLeanOuter := 1 /- theorem FakeLeanInner : True := trivial -/ def FakeLeanAfterInner := 2 -/
def text : String := "def FakeLeanString := 1"

notation (name := lexicalNat) "lexicalNat" => Nat

@[simp] theorem h' (value : lexicalNat) : value = value := rfl

end Lexical
