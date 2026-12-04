# 🦀
class Scope:
    async def café(
        self, /, *,
        render: pkg.Callable[[types.Item | None, list[int],], tuple[str, ...]],
        empty: Callable[[], None],
        abstract: Callable[..., bool],
        callback: Callable[[Callable[[str], int]], None,],
    ) -> tuple[str, ...]:
        return ()
