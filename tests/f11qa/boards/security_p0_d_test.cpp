/* FCE Ultra - NES/Famicom Emulator
 *
 * Copyright notice for this file:
 *  Copyright (C) 2027 FCEUX11 Contributors
 *
 * This program is free software; you can redistribute it and/or modify
 * it under the terms of the GNU General Public License as published by
 * the Free Software Foundation; either version 2 of the License, or
 * (at your option) any later version.
 *
 * This program is distributed in the hope that it will be useful,
 * but WITHOUT ANY WARRANTY; without even the implied warranty of
 * MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
 * GNU General Public License for more details.
 *
 * You should have received a copy of the GNU General Public License
 * along with this program; if not, write to the Free Software
 * Foundation, Inc., 51 Franklin Street, Fifth Floor, Boston, MA  02110-1301  USA
 */

// Security P0 worker D -- S-05 regression lock.
//
// Defect: minizip copies a ZIP member name into the caller's fixed buffer
// without writing a NUL terminator when size_filename >= the buffer size
// (src/utils/unzip.cpp, unz64local_GetCurrentFileInfoInternal). The caller
// (src/drivers/Qt/fceu_archive.cpp) then runs strcmp() and
// std::string::assign() on that unterminated buffer -- an out-of-bounds read.
//
// Reachability: a well-formed ZIP whose ROM member has uncompressed_size == 0
// makes libarchive_OpenArchive() return nullptr (it only builds an FCEUFILE
// when fileSize > 0), so FCEUD_OpenArchive / FCEUD_OpenArchiveIndex fall back
// to minizip_OpenArchive(). Both of its read points (the strcmp() search and
// the fp->filename assignment) then consume the 512-byte stack buffer.
//
// The fixture below contains:
//   entry 0: a 604-byte member name (600 'A' + ".nes") with size 0 -- forces
//            the libarchive -> minizip fallback and the >= 512 byte name.
//   entry 1: "game.nes" with 16 bytes of stored data (control / normal path).
//
// Assertions: the name read back must be the 511-byte prefix (buffer size - 1)
// and therefore NUL-terminated; without the fix the observed std::string is
// either 512+ bytes (reading past the buffer) or the strcmp search misses and
// the open returns nullptr. Both legs are deterministic without a sanitizer.

#include <cstdint>
#include <cstdio>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <string>
#include <vector>

#include "file.h"
#include "utils/unzip.h"

// Defined in src/drivers/Qt/fceu_archive.cpp (linked through fceux11_drivers_qt).
// Called directly instead of through the FCEUD_* driver-callback forwarders so
// the real libarchive/minizip code paths run without a registered driver table.
ArchiveScanRecord fceWrapper_ScanArchive(std::string fname);
FCEUFILE* fceWrapper_OpenArchive(ArchiveScanRecord& asr, std::string& fname,
                                 std::string* innerFilename, int* userCancel);
FCEUFILE* fceWrapper_OpenArchiveIndex(ArchiveScanRecord& asr, std::string& fname,
                                      int innerIndex, int* userCancel);

static int failures = 0;

#define CHECK(cond, msg)                                      \
	do {                                                      \
		if (cond) {                                           \
			std::printf("PASS: %s\n", msg);                   \
		} else {                                              \
			std::printf("FAIL: %s\n", msg);                   \
			failures++;                                       \
		}                                                     \
	} while (0)

static uint32_t crc32_of(const uint8_t* data, size_t len)
{
	uint32_t crc = 0xFFFFFFFFu;
	for (size_t i = 0; i < len; i++) {
		crc ^= data[i];
		for (int b = 0; b < 8; b++)
			crc = (crc >> 1) ^ (0xEDB88320u & (0u - (crc & 1u)));
	}
	return ~crc;
}

static void put16(std::vector<uint8_t>& out, uint16_t v)
{
	out.push_back(static_cast<uint8_t>(v & 0xFF));
	out.push_back(static_cast<uint8_t>((v >> 8) & 0xFF));
}

static void put32(std::vector<uint8_t>& out, uint32_t v)
{
	out.push_back(static_cast<uint8_t>(v & 0xFF));
	out.push_back(static_cast<uint8_t>((v >> 8) & 0xFF));
	out.push_back(static_cast<uint8_t>((v >> 16) & 0xFF));
	out.push_back(static_cast<uint8_t>((v >> 24) & 0xFF));
}

struct ZipEntry {
	std::string name;
	std::string data;
};

// Minimal stored (method 0) ZIP writer: enough for both libarchive and the
// bundled minizip central-directory reader.
static bool write_zip(const std::string& path, const std::vector<ZipEntry>& entries)
{
	std::vector<uint8_t> body;
	struct Central {
		uint32_t offset;
		uint32_t size;
		uint32_t crc;
		std::string name;
	};
	std::vector<Central> central;

	for (const ZipEntry& e : entries) {
		const uint32_t offset = static_cast<uint32_t>(body.size());
		const uint32_t size = static_cast<uint32_t>(e.data.size());
		const uint32_t crc = crc32_of(
			reinterpret_cast<const uint8_t*>(e.data.data()), e.data.size());

		put32(body, 0x04034b50u);          // local file header signature
		put16(body, 20);                   // version needed
		put16(body, 0);                    // flags
		put16(body, 0);                    // method: stored
		put16(body, 0);                    // mod time
		put16(body, 0);                    // mod date
		put32(body, crc);
		put32(body, size);                 // compressed size
		put32(body, size);                 // uncompressed size
		put16(body, static_cast<uint16_t>(e.name.size()));
		put16(body, 0);                    // extra len
		body.insert(body.end(), e.name.begin(), e.name.end());
		body.insert(body.end(), e.data.begin(), e.data.end());

		central.push_back(Central{ offset, size, crc, e.name });
	}

	const uint32_t cdOffset = static_cast<uint32_t>(body.size());
	for (const Central& c : central) {
		put32(body, 0x02014b50u);          // central directory header signature
		put16(body, 20);                   // version made by
		put16(body, 20);                   // version needed
		put16(body, 0);                    // flags
		put16(body, 0);                    // method
		put16(body, 0);                    // mod time
		put16(body, 0);                    // mod date
		put32(body, c.crc);
		put32(body, c.size);               // compressed size
		put32(body, c.size);               // uncompressed size
		put16(body, static_cast<uint16_t>(c.name.size()));
		put16(body, 0);                    // extra len
		put16(body, 0);                    // comment len
		put16(body, 0);                    // disk number start
		put16(body, 0);                    // internal attrs
		put32(body, 0);                    // external attrs
		put32(body, c.offset);             // local header offset
		body.insert(body.end(), c.name.begin(), c.name.end());
	}
	const uint32_t cdSize = static_cast<uint32_t>(body.size()) - cdOffset;

	put32(body, 0x06054b50u);              // end of central directory
	put16(body, 0);                        // disk number
	put16(body, 0);                        // cd start disk
	put16(body, static_cast<uint16_t>(central.size()));
	put16(body, static_cast<uint16_t>(central.size()));
	put32(body, cdSize);
	put32(body, cdOffset);
	put16(body, 0);                        // comment len

	std::ofstream f(path, std::ios::binary | std::ios::trunc);
	if (!f) return false;
	f.write(reinterpret_cast<const char*>(body.data()),
		static_cast<std::streamsize>(body.size()));
	return f.good();
}

int main()
{
	std::setvbuf(stdout, nullptr, _IONBF, 0);
	std::printf("=== security_p0_d_test (S-05 minizip member-name NUL) ===\n");

	const std::filesystem::path dir =
		std::filesystem::temp_directory_path() / "f11_security_p0_d_test";
	std::error_code ec;
	std::filesystem::remove_all(dir, ec);
	std::filesystem::create_directories(dir, ec);
	const std::string zipPath = (dir / "longname.zip").string();

	const std::string longName = std::string(600, 'A') + ".nes";   // 604 bytes >= 512
	const std::string shortData(16, '\0');
	std::vector<ZipEntry> entries;
	entries.push_back(ZipEntry{ longName, std::string() });          // size 0 -> libarchive nullptr
	entries.push_back(ZipEntry{ std::string("game.nes"), shortData });
	const bool wrote = write_zip(zipPath, entries);
	CHECK(wrote, "S-05 setup: crafted ZIP written");
	if (!wrote) {
		std::printf("RESULT: FAILED (%d)\n", failures);
		return 1;
	}

	// ---- Scan: libarchive is tried first; the fixture must be readable there
	// and must expose the full (untruncated) 604-byte member name.
	ArchiveScanRecord asr = fceWrapper_ScanArchive(zipPath);
	CHECK(asr.type == 1, "S-05 scan1: libarchive scanned the archive");
	CHECK(asr.files.size() == 2, "S-05 scan2: two members enumerated");
	if (asr.files.size() == 2) {
		CHECK(asr.files[0].name == longName,
		      "S-05 scan3: member 0 keeps its full 604-byte name in the scan record");
		CHECK(asr.files[0].size == 0,
		      "S-05 scan4: member 0 has uncompressed_size 0 (forces minizip fallback)");
		CHECK(asr.files[1].name == "game.nes",
		      "S-05 scan5: member 1 is the normal control entry");
	}

	// ---- Leg a: index open of member 0. libarchive finds the entry but its
	// fileSize == 0 -> returns nullptr -> minizip_OpenArchive() reads the
	// 604-byte name into char[512].
	int cancel = 0;
	{
		std::string path = zipPath;
		FCEUFILE* fp = fceWrapper_OpenArchiveIndex(asr, path, 0, &cancel);
		CHECK(fp != nullptr,
		      "S-05a1: size-0 member falls back to minizip and opens");
		if (fp != nullptr) {
			CHECK(fp->filename.size() == 511,
			      "S-05a2: member name truncated to buffer size - 1 (511)");
			CHECK(fp->filename == std::string(511, 'A'),
			      "S-05a3: truncated name is the 511-byte prefix");
			CHECK(fp->filename.size() < 512,
			      "S-05a4: name does not overrun the 512-byte buffer");
			delete fp;
		}
	}

	// ---- Leg b: search-by-name path. The caller passes the truncated name;
	// libarchive compares against the full 604-byte name and misses, then
	// minizip_OpenArchive()'s strcmp() matches the NUL-terminated prefix.
	{
		std::string path = zipPath;
		std::string truncated(511, 'A');
		FCEUFILE* fp = fceWrapper_OpenArchive(asr, path, &truncated, &cancel);
		CHECK(fp != nullptr,
		      "S-05b1: minizip strcmp search matches the NUL-terminated prefix");
		if (fp != nullptr) {
			CHECK(fp->filename == truncated,
			      "S-05b2: returned member name equals the 511-byte prefix");
			CHECK(fp->filename.size() == 511,
			      "S-05b3: returned member name is NUL-terminated at 511");
			delete fp;
		}
	}

	// ---- Leg c: normal control entry still opens with its full data (the
	// libarchive path for fileSize > 0 is untouched).
	{
		std::string path = zipPath;
		std::string normal = "game.nes";
		FCEUFILE* fp = fceWrapper_OpenArchive(asr, path, &normal, &cancel);
		CHECK(fp != nullptr, "S-05c1: normal member opens");
		if (fp != nullptr) {
			CHECK(fp->filename == "game.nes",
			      "S-05c2: normal member name is intact");
			CHECK(fp->size == 16,
			      "S-05c3: normal member size is intact");
			delete fp;
		}
	}

	// ---- Leg d: deterministic NUL contract at the minizip layer ----------
	// The legs above observe the resulting std::string, which hides a missing
	// terminator whenever the byte right after the copied name happens to be
	// zero on the stack (that is exactly how the two-layer mutant survived).
	// Drive unzGetCurrentFileInfo() into a buffer pre-filled with a non-zero
	// pattern so a missing NUL is always visible.
	{
		unzFile zf = unzOpen(zipPath.c_str());
		CHECK(zf != nullptr, "S-05d0: unzOpen on the crafted ZIP");
		if (zf != nullptr)
		{
			const int rc = unzGoToFirstFile(zf);
			CHECK(rc == UNZ_OK, "S-05d1: first member positioned");
			char buf[512];
			std::memset(buf, 0xAA, sizeof(buf));
			unz_file_info fi;
			std::memset(&fi, 0, sizeof(fi));
			unzGetCurrentFileInfo(zf, &fi, buf, sizeof(buf), nullptr, 0, nullptr, 0);
			CHECK(buf[sizeof(buf) - 1] == '\0',
			      "S-05d2: member name is NUL-terminated inside the caller buffer");
			if (buf[sizeof(buf) - 1] == '\0')
			{
				CHECK(std::strlen(buf) < sizeof(buf),
				      "S-05d3: strlen stays inside the buffer");
			}
			unzClose(zf);
		}
	}

	std::filesystem::remove_all(dir, ec);

	if (failures != 0) {
		std::printf("RESULT: FAILED (%d)\n", failures);
		return 1;
	}
	std::printf("RESULT: PASSED\n");
	return 0;
}
