class Empty(): pass


class Café(
    pkg.Repository[dict[str, list[pkg.Node | None]]],
    mixins.Serializable,  # The trailing comma belongs to the base list.
):
    class Nested(pkg.Record[tuple[int,]],): pass

    def read(self, key: pkg.Key) -> pkg.Node | None:
        return self.get(key)


class Final(Café): pass
