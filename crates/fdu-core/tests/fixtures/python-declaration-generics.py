class Store:
    def café(
        self,
        values: pkg.Map[str, list[pkg.Item | None]],
        fallback: list[pkg.Item] | None = make_items(),
    ) -> dict[str, list[pkg.Item,]] | None:
        return values


async def consume(value: tuple[int,]) -> pkg.Result[list[int | None]]:
    return value


def trailing(value: None) -> list[int,]:
    return value
