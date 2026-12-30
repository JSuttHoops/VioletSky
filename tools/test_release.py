"""Exercise Store checks locally without GitHub, Docker or any accounts."""
import json
import struct
import unittest

import build
import bundle
import release


class Packaging(unittest.TestCase):
    def setUp(self):
        # Enough structure to exercise the packer. elf_check in the official
        # builder checks the real program's headers and relocation layout.
        code = bytearray(160_000)
        code[:6] = b"\x7fELF\x02\x01"
        struct.pack_into("<HH", code, 16, 3, 183)
        self.program = bytes(code) + build.manifest()
        self.commit = "a" * 40
        self.metadata = {
            "schema": 1, "artifact": release.ELF, "platform": "linux/arm64",
            "target": build.TARGET, "builder_sha256": release.BUILDER,
            "sha256": release.digest(self.program), "source_commit": self.commit,
        }

    def test_pins_build_target_commit_and_bytes(self):
        check = release.check_input
        check(self.program, json.dumps(self.metadata), self.commit)
        for key in self.metadata:
            with self.subTest(key=key), self.assertRaises(ValueError):
                check(self.program, json.dumps({**self.metadata, key: "wrong"}), self.commit)
        with self.assertRaises(ValueError):
            check(self.program[:64] + b"X" + self.program[65:], json.dumps(self.metadata), self.commit)

    def test_round_trip_and_account_binding(self):
        data = bundle.pack(self.program)
        self.assertEqual(bundle.recover(data), self.program)
        self.assertEqual(bundle.pack(self.program), data)
        self.assertEqual(release.policy(data), {
            "schema": 1, "package": "violetsky", "update_policy": "credential-migration",
            "artifact_sha256": release.digest(data), "credential_slots": ["account"],
        })

    def test_rejects_damaged_metadata_permission_table_and_payload(self):
        data = bundle.pack(self.program)
        _, _, _, _, index, _, mf, _, entry, _, _, table, *_ = struct.unpack_from("<8s14I", data)
        for offset in (0, index + 2, index + 16, mf, entry, table, 65536, len(data) - 1):
            with self.subTest(offset=offset), self.assertRaises(ValueError):
                changed = bytearray(data)
                changed[offset] ^= 1
                bundle.recover(bytes(changed))

    def test_rejects_missing_or_changed_permissions_and_test_builds(self):
        for program in (self.program[:-6], self.program.replace(b"camera", b"system"),
                        self.program[:56] + b"Test public feeds" + self.program[56:],
                        self.program.replace(b"\xb7\x00", b"\x3e\x00")):
            with self.assertRaises(ValueError):
                bundle.pack(program)


if __name__ == "__main__":
    unittest.main()
