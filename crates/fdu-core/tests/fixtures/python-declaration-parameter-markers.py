class Scope:
    def café(self, value: pkg.Value = Defaults.value(), /, other = Default(), *,
             flag: bool, optional: bool = Defaults.flag, after: str) -> pkg.Value | None:
        return value

    async def run(self, /, *args: list[str], flag: bool,
                  **kwargs: dict[str, int],) -> None:
        pass


def positional_only(value: str, /): return value


def optional_rest(*args: str,): pass


def keyword_rest(**kwargs: int,): pass


def literal_defaults(empty=None, enabled=True, disabled=False, missing=..., *,
                     callback: pkg.Callable[..., None]) -> tuple[int, ...]:
    pass


def debug_default(value=__debug__, *, flag: bool = __debug__): pass
