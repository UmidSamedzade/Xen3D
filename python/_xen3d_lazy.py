"""numpy, imported when it is first used: it takes longer to import than everything else here together."""
class _Numpy:
    def __getattr__(self, name):
        import numpy
        v = getattr(numpy, name)
        if name[:2] != '__': setattr(self, name, v)
        return v
np = _Numpy()
