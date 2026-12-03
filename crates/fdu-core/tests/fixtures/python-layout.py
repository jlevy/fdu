# module comment: def FakeModule(): pass
@wrap(
    café,  # def FakeDecorator(): pass
)
async def café(arg):
    """def FakeDocstring(): pass
    still text"""

# comment at column zero does not close a suite
    values = [
        1,
        # class FakeBracketComment: pass
        2,
    ]
    total = 1 + \
        2
    first = "def FakeLiteral(): pass"; second = 2
    formatted = f"""outer {
        (
            f"{f'{arg}'}"
            # def FakeFieldComment(): pass
        )
    } tail"""
    if arg:
        pass
    return formatted

def tabbed(flag):
	if flag:
		pass
	pass

def formfeed(flag):
     if flag:
            pass
    pass

def pending():
    if True:
        pass