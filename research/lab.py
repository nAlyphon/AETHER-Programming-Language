"""Export an offline viewer using actual compiler output."""
import argparse
import json
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("engine", type=Path)
    parser.add_argument("out", type=Path)
    parser.add_argument("--solver", default="z3")
    args = parser.parse_args()
    engine = args.engine.resolve(strict=True)

    def command(*words):
        return subprocess.check_output([str(engine), *map(str, words)], text=True, encoding="utf-8",
                                       stderr=subprocess.PIPE, timeout=20)

    data = {}
    for name in ("factorial", "monte_carlo", "gradient", "contracts", "benchmark"):
        filename = ROOT / "examples" / (name + ".ae")
        data[name] = {
            "Source": filename.read_text(encoding="utf-8"),
            "Tokens": command("lex", filename),
            "AST": command("ast", filename),
            "Types": command("check", filename),
            "Optimized IR": command("emit-ir", filename),
            "Unoptimized IR": command("emit-ir", filename, "--no-opt"),
            "CFG": command("emit-cfg", filename),
            "VM output": command("run", filename),
        }
        try:
            data[name]["Native lowering"] = command("emit-native", filename)
        except subprocess.CalledProcessError:
            data[name]["Native lowering"] = "This program is outside the scalar native subset."
        if name == "contracts":
            data[name]["Verification"] = command("verify", filename, "--solver", args.solver)
    template = (ROOT / "research/lab.html").read_text(encoding="utf-8")
    payload = json.dumps(data, ensure_ascii=True, separators=(",", ":")).replace("<", "\\u003c")
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(template.replace("/*DATA*/",payload),encoding="utf-8")


if __name__ == "__main__":
    main()
