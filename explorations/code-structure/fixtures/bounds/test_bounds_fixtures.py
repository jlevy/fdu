"""Check the input preconditions for the handwritten bounds expectations."""

import ast
import io
import json
import tokenize
import unittest
from collections import Counter
from pathlib import Path

DIRECTORY = Path(__file__).resolve().parent
MANIFEST = json.loads((DIRECTORY / "cases.json").read_bytes())
CASES = MANIFEST["cases"]


def source_for(case_name: str) -> bytes:
    return (DIRECTORY / CASES[case_name]["source"]).read_bytes()


class BoundsFixtureTests(unittest.TestCase):
    def test_expectations_distinguish_information_loss(self):
        self.assertEqual(MANIFEST["status"], "pending_production_scanner")
        groups = {
            "truncated": ("exact", {"symbol_records", "reference_records", "signature_bytes", "doc_bytes"}),
            "capped": ("lower_bound", {"identity_entries", "indentation_levels", "pending_header_bytes"}),
            "unreliable": ("trusted_prefix", {"lost_string_context"}),
        }
        self.assertEqual(set(CASES), set().union(*(names for _, names in groups.values())))
        for outcome, (precision, names) in groups.items():
            for name in names:
                with self.subTest(case=name):
                    case = CASES[name]
                    self.assertEqual(case["outcome"], outcome)
                    self.assertEqual(case["tally"]["precision"], precision)
                    if outcome != "unreliable":
                        self.assertGreater(case["limit"], 0)

    def test_symbol_and_identity_caps_use_the_same_repeated_names(self):
        symbol_case = CASES["symbol_records"]
        identity_case = CASES["identity_entries"]
        self.assertEqual(source_for("symbol_records"), source_for("identity_entries"))
        tree = ast.parse(source_for("symbol_records"))
        names = [node.targets[0].id for node in tree.body]
        self.assertEqual(names, ["alpha", "beta", "gamma", "alpha", "gamma"])
        distinct = list(dict.fromkeys(names))
        for case in (symbol_case, identity_case):
            self.assertLess(case["limit"], len(distinct))
            self.assertEqual(case["retained_names"], distinct[: case["limit"]])
            self.assertEqual(case["tally"]["facet"], "entities")
        self.assertEqual(symbol_case["tally"]["count"], len(distinct))
        self.assertEqual(identity_case["tally"]["count"], identity_case["limit"])

    def test_reference_cap_preserves_a_repeated_kept_reference(self):
        case = CASES["reference_records"]
        (declaration,) = ast.parse(source_for("reference_records")).body
        references = [parameter.annotation.id for parameter in declaration.args.args]
        self.assertEqual(references, ["Alpha", "Beta", "Gamma", "Alpha"])
        counts = Counter(references)
        self.assertGreater(len(counts), case["limit"])
        self.assertEqual(case["tally"], {"facet": "entities", "precision": "exact", "count": 1})
        self.assertEqual(case["retained_references"], dict(list(counts.items())[: case["limit"]]))
        self.assertGreater(case["retained_references"]["Alpha"], 1)

    def test_text_caps_bind_while_one_complete_declaration_exists(self):
        source = source_for("signature_bytes")
        self.assertEqual(source, source_for("doc_bytes"))
        (declaration,) = ast.parse(source).body
        signature = source.splitlines()[declaration.lineno - 1]
        doc = ast.get_docstring(declaration).encode("utf-8")
        for field, original in (("signature_bytes", signature), ("doc_bytes", doc)):
            case = CASES[field]
            self.assertEqual(case["retained_names"], [declaration.name])
            self.assertEqual(case["tally"], {"facet": "entities", "precision": "exact", "count": 1})
            self.assertGreater(len(original), case["limit"])
        with self.assertRaises(UnicodeDecodeError):
            doc[: CASES["doc_bytes"]["limit"]].decode("utf-8")

    def test_protective_limits_intervene_before_a_later_declaration(self):
        nesting = CASES["indentation_levels"]
        source = source_for("indentation_levels")
        before, block, after = ast.parse(source).body
        self.assertEqual(nesting["retained_names"], [before.targets[0].id])
        self.assertEqual(after.targets[0].id, "after")
        self.assertIsInstance(block, ast.If)
        depth = 0
        max_depth = 0
        for token in tokenize.tokenize(io.BytesIO(source).readline):
            if token.type == tokenize.INDENT:
                depth += 1
                max_depth = max(depth, max_depth)
            elif token.type == tokenize.DEDENT:
                depth -= 1
        self.assertEqual(max_depth, nesting["limit"] + 1)
        self.assertEqual(nesting["tally"], {"facet": "entities", "precision": "lower_bound", "count": 1})

        lookahead = CASES["pending_header_bytes"]
        source = source_for("pending_header_bytes")
        start = source.index(b"<Parameter,>")
        arrow = source.index(b"=>", start)
        self.assertGreater(arrow - start, lookahead["limit"])
        self.assertIn(b"const longArrow = ", source[:start])
        self.assertIn(b"const after = 2;", source[arrow:])
        self.assertEqual(lookahead["excluded_names"], ["longArrow"])
        self.assertEqual(lookahead["tally"], {"facet": "functions", "precision": "lower_bound", "count": 0})

    def test_unclosed_string_hides_the_apparent_declaration(self):
        case = CASES["lost_string_context"]
        source = source_for("lost_string_context")
        tokens = tokenize.tokenize(io.BytesIO(source).readline)
        names = []
        with self.assertRaisesRegex(tokenize.TokenError, "multi-line string"):
            for token in tokens:
                if token.type == tokenize.NAME:
                    names.append(token.string)
        self.assertEqual(case["trusted_names"], ["before"])
        self.assertEqual(case["excluded_names"], ["apparent"])
        self.assertEqual(names, ["def", "before", "pass", "text"])
        self.assertIn(b"def apparent():", source)
        self.assertEqual(case["tally"], {"facet": "functions", "precision": "trusted_prefix", "count": 1})


if __name__ == "__main__":
    unittest.main()
