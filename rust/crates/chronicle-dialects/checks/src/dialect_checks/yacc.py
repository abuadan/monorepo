"""Reading a grammar file of yacc's family as text: `gram.y` of PostgreSQL and `parse.y` of SQLite."""


def without_code(text: str) -> str:
    """`text` without its comments and its actions in braces."""
    kept: list[str] = []
    depth = at = 0
    while at < len(text):
        char = text[at]
        if text.startswith("/*", at):
            at = text.index("*/", at) + 2
            kept.append(" " if not depth else "")
        elif text.startswith("//", at):
            at = text.index("\n", at)
        elif char in "\"'":
            end = at + 1
            while text[end] != char:
                end += 2 if text[end] == "\\" else 1
            if not depth:
                kept.append(text[at : end + 1])
            at = end + 1
        else:
            depth += (char == "{") - (char == "}")
            if not depth and char != "}":
                kept.append(char)
            at += 1
    return "".join(kept)
