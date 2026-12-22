"""RNA data paths: `pose.bones["Arm"].location[0]`, `["custom"]`, `modifiers["A"].strength`."""
import ast, re

_TOKEN = re.compile(r'\.?([A-Za-z_]\w*)|\[("(?:\\.|[^"\\])*"|\'(?:\\.|[^\'\\])*\'|-?\d+)\]')


def tokens(path):
    i, out = 0, []
    while i < len(path):
        m = _TOKEN.match(path, i)
        if not m: raise ValueError(f'path "{path}" is not valid at position {i}')
        out.append(('a', m[1]) if m[1] else ('i', ast.literal_eval(m[2]))); i = m.end()
    return out


def resolve(s, path, coerce=True):
    t = tokens(path); v = s.shape_keys if t and t[0] == ('a', 'key_blocks') and type(s).__name__ == 'Mesh' else s
    for k, x in t:
        try: v = getattr(v, x) if k == 'a' else v[x]
        except (AttributeError, KeyError, IndexError, TypeError) as e: raise ValueError(f'{type(s).__name__}.path_resolve("{path}") could not be resolved: {e}') from None
    return v


def enum_items(s, path):
    t = tokens(path); o = s
    for k, x in t[:-1]: o = getattr(o, x) if k == 'a' else o[x]
    return o.bl_rna.properties[t[-1][1]].enum_items
