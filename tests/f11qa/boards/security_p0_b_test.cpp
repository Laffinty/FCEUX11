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

// Security P0 batch B -- S-02 (gwavi.cpp nested LIST stack overflow) and
// S-03 + N-02 (getFileBaseName capacity contract / sizeof(pointer) bug).
//
// S-02 legs:
//   S02a: a RIFF/AVI carrying >= 86 nested LIST chunks must survive
//         gwavi_t::openIn() + riffwalk() without smashing the stack.
//         The old readList()/readChunk() wrote memset(indent,' ',lvl*3)
//         into a 256-byte local buffer at every nesting level; at
//         depth >= 86 that runs off the end of the stack frame.  The
//         innermost list also drives readChunk() to the same depth
//         (the second indent site), so both sites are exercised.
// S-03 / N-02 legs:
//   S03a: over-long basename is truncated and NUL terminated, and nothing
//         past the caller's buffer is touched.
//   S03b: small destination buffers truncate and NUL terminate.
//   N02a: suffix is NOT truncated to sizeof(char*) bytes (old code passed
//         sizeof(suffix) == 8 on x64 / 4 on x86 instead of the real
//         capacity); a 13-char extension must come back intact.
//   N02b: suffix copy honours suffixSize and NUL terminates.
//   S03c: path separators, no-extension and NULL/zero-size guards.

#include <cstdio>
#include <cstring>
#include <cstdint>
#include <filesystem>
#include <fstream>
#include <string>
#include <vector>

#include "Qt/ConsoleUtilities.h"
#include "Qt/avi/gwavi.h"

static int failures = 0;

#define CHECK(cond, msg)                                     \
	do {                                                     \
		if (cond) {                                          \
			std::printf("PASS: %s\n", msg);                  \
		} else {                                             \
			std::printf("FAIL: %s\n", msg);                  \
			failures++;                                      \
		}                                                    \
	} while (0)

static void appendU32(std::vector<unsigned char> &v, uint32_t x)
{
	v.push_back((unsigned char)(x & 0xFF));
	v.push_back((unsigned char)((x >> 8) & 0xFF));
	v.push_back((unsigned char)((x >> 16) & 0xFF));
	v.push_back((unsigned char)((x >> 24) & 0xFF));
}

static void appendFourcc(std::vector<unsigned char> &v, const char *s)
{
	for (int i = 0; i < 4; i++)
	{
		v.push_back((unsigned char)s[i]);
	}
}

// Build a minimal RIFF/AVI with depth nested LIST chunks (each listType
// "movi"); the innermost list holds a single zero-length JUNK chunk.
// Layout accounting mirrors gwavi.cpp's own size bookkeeping:
//   listSize(1) = 4 (listType) + 8 (JUNK header) = 12
//   listSize(d) = 4 (listType) + 4 ("LIST") + 4 (size) + listSize(d-1)
//               = 12 * d
//   RIFF payload = 4 ("AVI ") + 12 * depth + 8
static std::vector<unsigned char> buildNestedAvi(int depth)
{
	std::vector<unsigned char> v;

	appendFourcc(v, "RIFF");
	appendU32(v, (uint32_t)(4 + 12 * depth + 8));
	appendFourcc(v, "AVI ");
	for (int d = depth; d >= 1; d--)
	{
		appendFourcc(v, "LIST");
		appendU32(v, (uint32_t)(12 * d));
		appendFourcc(v, "movi");
	}
	appendFourcc(v, "JUNK");
	appendU32(v, 0);
	return v;
}

static void testNestedAvi(void)
{
	const int depth = 256;   // contract: >= 86; well past the old 256B indent
	const std::vector<unsigned char> bytes = buildNestedAvi(depth);

	const std::filesystem::path p =
		std::filesystem::temp_directory_path() / "fceux11_sec_p0_b_nested.avi";
	{
		std::ofstream f(p, std::ios::binary | std::ios::trunc);
		f.write(reinterpret_cast<const char *>(bytes.data()),
				(std::streamsize)bytes.size());
	}
	CHECK(std::filesystem::exists(p), "S02a0 nested AVI fixture written");
	CHECK(bytes.size() == (size_t)(12 * depth + 20), "S02a3 fixture size accounting");

	{
		gwavi_t gw;
		CHECK(gw.openIn(p.string().c_str()) == 0, "S02a1 openIn() succeeds");
		CHECK(gw.riffwalk() == 0, "S02a2 riffwalk() over 256 nested LISTs returns 0");
	}

	std::error_code ec;
	std::filesystem::remove(p, ec);
}

static void testGetFileBaseName(void)
{
	// ---- S03a: over-long basename is truncated + NUL terminated ----
	{
		struct {
			char base[512];
			char guard[32];
		} buf;
		memset(&buf, 0xCC, sizeof(buf));

		std::string longname(700, 'A');
		longname += ".nes";
		longname = "C:\\roms\\" + longname;

		const int end = getFileBaseName(longname.c_str(), buf.base, sizeof(buf.base));

		CHECK(strlen(buf.base) == 511, "S03a1 long basename truncated to 511 chars");
		CHECK(buf.base[511] == '\0', "S03a2 truncated basename is NUL terminated");
		CHECK(end == 511, "S03a3 return value matches truncated length");
		bool guardOk = true;
		for (size_t i = 0; i < sizeof(buf.guard); i++)
		{
			if ((unsigned char)buf.guard[i] != 0xCC)
			{
				guardOk = false;
			}
		}
		CHECK(guardOk, "S03a4 nothing written past the caller's buffer");
	}

	// ---- S03b: small destination truncates + NUL terminates ----
	{
		struct {
			char base[8];
			char guard[16];
		} buf;
		memset(&buf, 0xCC, sizeof(buf));

		const int end = getFileBaseName("abcdefghijklmno.nes", buf.base, sizeof(buf.base));

		CHECK(strlen(buf.base) == 7, "S03b1 small base buffer truncated to size-1");
		CHECK(buf.base[7] == '\0', "S03b2 small base buffer NUL terminated");
		CHECK(end == 7, "S03b3 return value matches");
		bool guardOk = true;
		for (size_t i = 0; i < sizeof(buf.guard); i++)
		{
			if ((unsigned char)buf.guard[i] != 0xCC)
			{
				guardOk = false;
			}
		}
		CHECK(guardOk, "S03b4 nothing written past the small buffer");
	}

	// ---- N02a: extension is NOT truncated to sizeof(pointer) ----
	{
		char base[512];
		char suffix[64];
		memset(base, 0xCC, sizeof(base));
		memset(suffix, 0xCC, sizeof(suffix));

		const int end = getFileBaseName("C:\\roms\\MyGame.verylongext",
				base, sizeof(base), suffix, sizeof(suffix));

		CHECK(strcmp(base, "MyGame") == 0, "N02a1 base strips the extension");
		CHECK(end == 6, "N02a2 return value is the base length");
		// Old code passed sizeof(suffix) == sizeof(char*) (8 on x64, 4 on
		// x86) as the capacity: this 13-char suffix came back as ".verylo".
		CHECK(strcmp(suffix, ".verylongext") == 0,
				"N02a3 long extension survives intact (not cut to sizeof(pointer))");
		CHECK(strlen(suffix) > 8, "N02a4 extension longer than 8 bytes preserved");
	}

	// ---- N02b: suffix copy honours suffixSize + NUL terminates ----
	{
		struct {
			char base[64];
			char suffix[4];
			char guard[16];
		} buf;
		memset(&buf, 0xCC, sizeof(buf));

		getFileBaseName("dir/Game.nes", buf.base, sizeof(buf.base),
				buf.suffix, sizeof(buf.suffix));

		CHECK(strcmp(buf.base, "Game") == 0, "N02b1 base name");
		CHECK(strcmp(buf.suffix, ".ne") == 0, "N02b2 suffix truncated to suffixSize-1");
		CHECK(buf.suffix[3] == '\0', "N02b3 suffix NUL terminated");
		bool guardOk = true;
		for (size_t i = 0; i < sizeof(buf.guard); i++)
		{
			if ((unsigned char)buf.guard[i] != 0xCC)
			{
				guardOk = false;
			}
		}
		CHECK(guardOk, "N02b4 suffix write stays inside suffix buffer");
	}

	// ---- S03c: separators / no extension / guards ----
	{
		char base[64], suffix[32];
		int end = getFileBaseName("x/y\\z\\Rom No Ext", base, sizeof(base),
				suffix, sizeof(suffix));
		CHECK(strcmp(base, "Rom No Ext") == 0 && end == 10, "S03c1 no extension: base intact");
		CHECK(suffix[0] == '\0', "S03c2 no extension: suffix emptied");

		end = getFileBaseName(nullptr, base, sizeof(base));
		CHECK(end == 0 && base[0] == '\0', "S03c3 NULL filepath yields empty base");

		memset(base, 0xCC, sizeof(base));
		memset(suffix, 0xCC, sizeof(suffix));
		end = getFileBaseName("Game.nes", base, 0, suffix, sizeof(suffix));
		CHECK(end == 0 && suffix[0] == '\0', "S03c4 zero baseSize is rejected safely");
		CHECK((unsigned char)base[0] == 0xCC, "S03c5 zero baseSize writes nothing");

		suffix[0] = 'x';
		suffix[1] = 0;
		end = getFileBaseName("Game.nes", base, sizeof(base), suffix, 0);
		CHECK(strcmp(base, "Game") == 0, "S03c6 suffixSize 0 leaves base intact");
		CHECK(suffix[0] == 'x', "S03c7 suffixSize 0 writes nothing to suffix");
		(void)end;
	}
}

int main()
{
	std::setvbuf(stdout, nullptr, _IONBF, 0);

	testNestedAvi();
	testGetFileBaseName();

	std::printf("security_p0_b_test: %s (%d failure%s)\n",
			failures == 0 ? "PASS" : "FAIL",
			failures, failures == 1 ? "" : "s");
	return failures == 0 ? 0 : 1;
}
