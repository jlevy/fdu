# Nested named definitions survive; local values and instance attributes do not.
"""A small scope fixture."""
café = 1
café = 2


class Box:
    """Stores a value."""

    value: int = 0

    def __init__(self):
        self.local = 1

    def size(self):
        def inner():
            return 1

        local = lambda: 2
        return inner()
