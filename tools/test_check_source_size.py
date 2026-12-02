import tempfile
import unittest
from pathlib import Path

from check_source_size import (FILE_CEILINGS, FUNCTION_CEILINGS, FUNCTION_LIMIT, LIMIT, SOURCE,
                               functions, long_functions, oversized)


def write(folder, name, lines):
    path = folder / name
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text('\n'.join('x' for _ in range(lines)) + '\n', encoding='utf-8')


class CheckSourceSize(unittest.TestCase):
    def test_files_over_the_limit_or_their_own_ceiling_are_listed(self):
        with tempfile.TemporaryDirectory() as temp:
            folder = Path(temp)
            write(folder, 'small.rs', 10)
            write(folder, 'at_limit.rs', 100)
            write(folder, 'over.rs', 101)
            write(folder, 'nested/over_too.rs', 150)
            write(folder, 'allowed.rs', 180)
            write(folder, 'allowed_but_grown.rs', 201)
            write(folder, 'native_adapter/v074/layout.rs', 500)
            write(folder, 'ignored.txt', 500)
            ceilings = {'allowed.rs': 200, 'allowed_but_grown.rs': 200}
            self.assertEqual(
                oversized(folder, limit=100, ceilings=ceilings),
                [('allowed_but_grown.rs', 201, 200), ('nested/over_too.rs', 150, 100), ('over.rs', 101, 100)],
            )

    def test_a_function_runs_from_its_fn_line_to_its_closing_brace(self):
        text = '\n'.join([
            '/// fn not_this() {}',
            'fn short() -> [u8; 2] { [0; 2] }',
            'pub(crate) unsafe fn long(a: usize) -> usize {',
            '    let s = "}"; let c = \'}\'; // }',
            '    let r = r#"fn fake() {"#;',
            '    a',
            '}',
            'trait T { fn declared(&self); }',
        ])
        self.assertEqual(functions(text), [('short', 2, 1), ('long', 3, 5)])

    def test_functions_over_the_limit_or_their_own_ceiling_are_listed(self):
        with tempfile.TemporaryDirectory() as temp:
            folder = Path(temp)
            body = lambda n: 'fn f() {\n' + 'x;\n' * (n - 2) + '}\n'
            (folder / 'a.rs').write_text(body(10) + body(11).replace('fn f', 'fn g'), encoding='utf-8')
            (folder / 'b.rs').write_text(body(12).replace('fn f', 'fn h'), encoding='utf-8')
            self.assertEqual(long_functions(folder, limit=10, ceilings={'b.rs::h': 12}), [('a.rs::g', 11, 11, 10)])

    def test_every_ceiling_names_a_real_file_or_function_above_the_limit(self):
        for relative, ceiling in FILE_CEILINGS.items():
            self.assertTrue((SOURCE / relative).is_file(), relative)
            self.assertGreater(ceiling, LIMIT, relative)
        names = {key for key, *_ in long_functions(every=True)}
        for key, ceiling in FUNCTION_CEILINGS.items():
            self.assertIn(key, names)
            self.assertGreater(ceiling, FUNCTION_LIMIT, key)

    def test_the_mod_passes_its_own_check(self):
        self.assertEqual(oversized(), [])
        self.assertEqual(long_functions(), [])


if __name__ == '__main__':
    unittest.main()
