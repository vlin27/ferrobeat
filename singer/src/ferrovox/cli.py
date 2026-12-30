import json
import sys

from . import Problem

USAGE = """\
ferrovox mcp               run the MCP server
ferrovox setup             download the singing model
ferrovox sing song.json    sing a file with the same fields as the 'sing' tool"""


def main() -> None:
    try:
        match sys.argv[1:]:
            case ["mcp"]:
                from .server import server

                server.run()
            case ["setup"]:
                from . import setup

                setup.install()
            case ["sing", path]:
                from . import studio

                with open(path, encoding="utf-8") as f:
                    print(json.dumps(studio.sing(**json.load(f)), indent=1))
            case _:
                sys.exit(USAGE)
    except Problem as e:
        sys.exit(str(e))
