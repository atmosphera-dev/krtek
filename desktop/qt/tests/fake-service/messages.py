# SPDX-License-Identifier: GPL-3.0-or-later
"""The messages and calls of the protos, read from the .proto files when the program starts.

So there is no generated code, and no version of it that has to fit to the installed protobuf.
"""
import subprocess
import tempfile
from pathlib import Path

from google.protobuf import descriptor_pb2, descriptor_pool, json_format, message_factory

PROTOS = Path(__file__).resolve().parents[4] / "mullvad-management-interface/proto"
PACKAGES = ("mullvad_daemon.management_interface", "mullvad_daemon.relay_selector",
            "google.protobuf")


def _load():
    with tempfile.NamedTemporaryFile() as file:
        subprocess.run(["protoc", f"--proto_path={PROTOS}", "--include_imports",
                        f"--descriptor_set_out={file.name}", "management_interface.proto",
                        "relay_selector.proto"], check=True)
        files = descriptor_pb2.FileDescriptorSet.FromString(Path(file.name).read_bytes())
    pool = descriptor_pool.DescriptorPool()
    for each in files.file:
        pool.Add(each)
    return pool


POOL = _load()
# protobuf before 4.22, as in Debian 13, gives the same class only from the same factory.
_class_of = getattr(message_factory, "GetMessageClass", None) \
    or message_factory.MessageFactory(POOL).GetPrototype


def message_class(name):
    """The class of a message by its short name, such as "Settings" or "Empty"."""
    for package in PACKAGES:
        try:
            return _class_of(POOL.FindMessageTypeByName(f"{package}.{name}"))
        except KeyError:
            pass
    raise KeyError(name)


def update(message, values):
    """Merges values in the form of JSON: names as in the protos, bytes as base64."""
    json_format.ParseDict(values, message, descriptor_pool=POOL)
    return message


def new(name, values=None):
    return update(message_class(name)(), {} if values is None else values)


def to_json(message):
    return json_format.MessageToDict(message, preserving_proto_field_name=True,
                                     descriptor_pool=POOL)


def calls():
    """Every call of both services: service, method, class of the request, class of the answer."""
    for service in ("management_interface.ManagementService", "relay_selector.RelaySelectorService"):
        descriptor = POOL.FindServiceByName(f"mullvad_daemon.{service}")
        for method in descriptor.methods:
            yield (descriptor.full_name, method.name, _class_of(method.input_type),
                   _class_of(method.output_type))
