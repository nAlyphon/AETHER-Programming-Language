"""Reproduce the native differential check, Python numerical validation and timings."""
import argparse
import json
import math
import os
from pathlib import Path
import platform
import statistics
import subprocess
import tempfile
import time


ROOT = Path(__file__).resolve().parents[1]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("engine", type=Path)
    parser.add_argument("--out", type=Path)
    parser.add_argument("--solver", default="z3")
    parser.add_argument("--require-solver", action="store_true")
    parser.add_argument("--cpu", default=platform.processor())
    args = parser.parse_args()
    engine = str(args.engine.resolve(strict=True))
    examples = ROOT / "examples"
    commands = {p.stem:p for p in examples.glob("*.ae")}
    source = commands["benchmark"]

    def run(*cmd):
        return subprocess.run(list(map(str, cmd)), capture_output=True, check=True, text=True, timeout=60)

    def vm(path, *opts):
        return run(engine, "run", path, *opts).stdout.splitlines()

    golden = {name:vm(path) for name, path in sorted(commands.items())}
    for name, path in commands.items():
        assert golden[name] == vm(path, "--no-opt"), name
    expected = sum(i*i + 5 for i in range(80_000))
    assert golden["benchmark"] == [str(expected)]
    assert golden["factorial"] == ["3628800"]
    assert golden["matching"] == ["3"]
    assert abs(float(golden["inventory"][0])-99.4) < 1e-12
    assert abs(float(golden["entropy"][0])+sum(p*math.log2(p) for p in (0.25,0.75))) < 1e-12

    reference = 100 * statistics.NormalDist().cdf(.205) - 100 * math.exp(-.02) * statistics.NormalDist().cdf(-.045)
    price, se = map(float,golden["monte_carlo"])
    assert abs(price-reference) < 4*se
    derivative = float(golden["gradient"][0])
    analytical = 12 + math.cos(2)
    f = lambda x: x**3+math.sin(x)
    h = .00001
    difference = (f(2+h)-f(2-h))/(2*h)
    assert abs(derivative-analytical) < 1e-12 and abs(derivative-difference) < 1e-7
    formal = run(engine,"verify",commands["contracts"],"--solver",args.solver).stdout
    if "successor: Proven" in formal or args.require_solver:
        assert "successor: Proven" in formal and "incorrect: Disproven" in formal and "absolute: Unknown" in formal

    def native_samples(binary):
        run(binary)
        measurements=[]
        for _ in range(7):
            trial=run(binary,"--metrics")
            assert trial.stdout.strip()==str(expected)
            measurements.append(int(trial.stderr.strip()))
        return measurements

    # Keep paths short enough for the Windows system linker.
    with tempfile.TemporaryDirectory(dir=ROOT / "target") as temp:
        suffix=".exe" if os.name=="nt" else ""
        binary=Path(temp)/("work"+suffix)
        t0=time.perf_counter_ns()
        run(engine,"build",source,"-o",binary)
        native_compile=time.perf_counter_ns()-t0
        native=native_samples(binary)
        raw=Path(temp)/("reference"+suffix)
        run("rustc",ROOT/"research/reference.rs","--edition=2021","-O","-o",raw)
        rust=native_samples(raw)
        for example in ("factorial","inventory","entropy","matching","contracts"):
            result=Path(temp)/(example+suffix)
            run(engine,"build",commands[example],"-o",result)
            assert run(result).stdout.splitlines()==golden[example], example
        overflow=Path(temp)/"overflow.ae"
        overflow.write_text("print(1); print(9223372036854775807 + 1);",encoding="utf-8")
        unsafe=Path(temp)/("overflow"+suffix)
        run(engine,"build",overflow,"-o",unsafe)
        for command in ([engine,"run",overflow],[unsafe]):
            failure=subprocess.run(command,capture_output=True,timeout=10)
            assert failure.returncode!=0 and not failure.stdout

    optimized=json.loads(run(engine,"bench",source,"--repeats","7").stdout)
    plain=json.loads(run(engine,"bench",source,"--no-opt","--repeats","7").stdout)
    stochastic=json.loads(run(engine,"bench",commands["monte_carlo"],"--repeats","7").stdout)
    python=[]
    for _ in range(7):
        begun=time.perf_counter_ns()
        i=total=0
        while i<80_000:
            total=total+i*i+5
            i+=1
        rendered=str(total)
        python.append(time.perf_counter_ns()-begun)
        assert rendered==str(expected)

    result={
        "environment":{"cpu":args.cpu,"os":platform.platform(),"rustc":run("rustc","-Vv").stdout,
            "python":platform.python_version(),"threads":1},
        "integer_loop":{"iterations":80_000,"expected":expected,"vm_optimized":optimized,"vm_unoptimized":plain,
            "aot":{"compile_ns_including_process":native_compile,"run_ns":native,"median_run_ns":statistics.median(native)},
            "rust_reference":{"run_ns":rust,"median_run_ns":statistics.median(rust)},
            "python_reference":{"run_ns":python,"median_run_ns":statistics.median(python)}},
        "monte_carlo":{"k":100_000,"seed":42,"estimate":price,"standard_error":se,"black_scholes":reference,
            "z_difference":(price-reference)/se,"vm_speed":stochastic},
        "autodiff":{"dual":derivative,"analytical":analytical,"central_difference":difference},
        "contracts":formal.splitlines(),"examples":golden,
    }
    if args.out:
        args.out.parent.mkdir(parents=True,exist_ok=True)
        args.out.write_text(json.dumps(result,indent=2,allow_nan=False)+"\n",encoding="utf-8")
    print(json.dumps({"integer_answer":expected,"native_differential":"passed",
                      "vm_median_ns":optimized["median_run_ns"], "aot_median_ns":statistics.median(native),
                      "mc_z":(price-reference)/se,"solver":formal.splitlines()[:2]}))


if __name__=="__main__":
    main()
