#!/usr/bin/python3

import argparse
import hashlib
import os
import subprocess
from pathlib import Path
from tempfile import TemporaryDirectory


MODELS = {
    "e5": (
        "intfloat/multilingual-e5-small",
        "614241f622f53c4eeff9890bdc4f31cfecc418b3",
        "onnx/model_qint8_avx512_vnni.onnx",
        "dd476dd0c2514e9b9be83aeb3853fac0763e0bdf4a71645407587d77c48a2d88",
    ),
    "minilm": (
        "sentence-transformers/paraphrase-multilingual-MiniLM-L12-v2",
        "e8f8c211226b894fcb81acc59f3b34ba3efd5f42",
        "onnx/model_qint8_arm64.onnx",
        "783fea82d71a58179b830a4dbd2d58447e640609e98eedf9ffa12622d375a672",
    ),
}
FILES = (
    "config.json",
    "tokenizer.json",
    "tokenizer_config.json",
    "special_tokens_map.json",
)


def sha256(path):
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def prepare(cache, model):
    repo, revision, graph, checksum = MODELS[model]
    destination = cache / model
    destination.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(dir=cache) as scratch:
        for name in (*FILES, graph):
            filename = "model.onnx" if name == graph else name
            path = destination / filename
            if path.is_file() and (name != graph or sha256(path) == checksum):
                continue
            staged = Path(scratch) / filename
            print(f"Downloading {model}/{filename}", flush=True)
            subprocess.run(
                [
                    "curl", "--fail", "--location", "--retry", "3", "--silent",
                    "--show-error", "--output", str(staged),
                    f"https://huggingface.co/{repo}/resolve/{revision}/{name}",
                ],
                check=True,
            )
            if name == graph and sha256(staged) != checksum:
                raise ValueError(f"Checksum mismatch for {repo}/{name}")
            staged.replace(path)
    print(destination)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("model", choices=(*MODELS, "all"))
    args = parser.parse_args()
    default_cache = Path.home() / "Library/Application Support/Mac Input Scenes/models"
    cache = Path(os.environ.get("MAC_INPUT_SCENES_MODELS", default_cache))
    for model in MODELS if args.model == "all" else [args.model]:
        prepare(cache, model)
