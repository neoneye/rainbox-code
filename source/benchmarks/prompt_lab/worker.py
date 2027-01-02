"""Run one local request in a child so Stop closes its Ollama connection."""
import json
import sys

from . import prompt_ab as ab


def local_model():
    model = next((m for m in ab.ollama("tags")["models"] if m["name"] == ab.MODEL), None)
    if not model or model.get("remote_host") or model.get("remote_model") or not model.get("digest"):
        raise ValueError(f"Install {ab.MODEL} locally in Ollama to start.")
    return model["digest"]


def main():
    request = json.load(sys.stdin)
    try:
        body = request.get("body")
        if body is None:
            value = local_model()
        elif body["model"] == ab.MODEL:
            # Keep the heavy System One dependencies out of every Gemma launch.
            value = ab.ollama("chat", body)
        else:
            from . import prompt_chains
            if body["model"] != prompt_chains.D3:
                raise ValueError("Unexpected prompt lab model")
            value = prompt_chains.invoke(body)
        print(json.dumps(dict(value=value)), flush=True)
    except Exception as exc:
        print(json.dumps(dict(error=str(exc) or type(exc).__name__)), flush=True)


if __name__ == "__main__":
    main()
