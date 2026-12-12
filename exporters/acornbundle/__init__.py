"""App-neutral `.acornbundle` emitter (acorn-export/1 + extras + runtime_profile).

This package has no dependency on any closed-format pack emitter. A caller
builds or loads an `acorn-export/1` document and asks us to write the bundle
directory. Source-format helpers compile `acorn-level/1` + `acorn-language/1`
into that document.
"""

from .emit import compile_export, write_bundle, emit_from_paths, sha256_file, sha256_bytes
from .validate import validate_bundle, Report
from .keyboard import derive_input_profiles
from . import translit

__all__ = [
    "compile_export", "write_bundle", "emit_from_paths",
    "validate_bundle", "Report", "sha256_file", "sha256_bytes",
    "derive_input_profiles", "translit",
]
