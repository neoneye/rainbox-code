"""One local chat request in a process the benchmark Stop button can kill."""
import json
import sys

from benchmarks.unified_diff import local_models, ollama


def main():
    job = json.load(sys.stdin)
    try:
        body = job["body"]
        if local_models().get(body["model"]) != job["digest"]:
            raise ValueError("The installed model changed. Refresh the model list.")
        print(json.dumps(ollama("chat", body)))
    except Exception as exc:
        print(json.dumps({"error": str(exc) or type(exc).__name__}))


if __name__ == "__main__":
    main()
