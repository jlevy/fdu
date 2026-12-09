-- A section controls scope without becoming an entity; example is also excluded.
namespace Fixtures
section

axiom Token : Type

def identity (value : Token) : Token := value

theorem h' (value : Token) : value = value := rfl

example (value : Token) : value = value := rfl

end
end Fixtures
