
# Disable C++20 module scanning for test targets (not needed, avoids
# MSVC standard-library header path issues in some environments).
set(CMAKE_CXX_SCAN_FOR_MODULES OFF)

# Shared link configuration for test executables
function(fceux11_add_test_executable target_name)
    add_executable(${target_name} ${ARGN})

    target_link_libraries(${target_name} PRIVATE
        fceux11_drivers_qt
        fceux11_drivers_common
        fceux11_core
        fceux11_boards
        fceux11_utils
    )

    if(FCEUX11_RUST_ENABLED AND FCEUX11_RUST_STATIC_LIB)
        add_dependencies(${target_name} fceux11_rust_build)
        target_link_libraries(${target_name} PRIVATE
            ${FCEUX11_RUST_STATIC_LIB}
        )
    endif()

    if(WIN32)
        target_link_libraries(${target_name} PRIVATE ntdll)
    endif()

    target_include_directories(${target_name} PRIVATE
        ${CMAKE_SOURCE_DIR}/src
        ${CMAKE_SOURCE_DIR}/src/drivers
    )

    # v0.3.9: tests link against fceux11_core, which transitively pulls
    # in version.h. Without __QT_DRIVER__ defined, version.h hits the
    # MSVC-only `#include "scmrev.h"` branch (pre-existing build
    # infrastructure gap; the generator script for scmrev.h was
    # removed in the v0.2.x `vc/` cleanup). Defining __QT_DRIVER__ on
    # test targets mirrors src/CMakeLists.txt:82 — the canonical
    # escape hatch the header was designed for. See plan v3 §5
    # v0.3.9 acceptance gate 2 (ctest pass) — unblocking this is a
    # test-infrastructure fix, not a v0.3.9 API change.
    target_compile_definitions(${target_name} PRIVATE __QT_DRIVER__)
endfunction()

# F11QA P1 — Headless test executable: links null driver instead of Qt.
function(fceux11_add_headless_test_executable target_name)
    add_executable(${target_name} ${ARGN})

    target_link_libraries(${target_name} PRIVATE
        fceux11_drivers_null
        fceux11_drivers_common
        fceux11_core
        fceux11_boards
        fceux11_utils
    )

    if(FCEUX11_RUST_ENABLED AND FCEUX11_RUST_STATIC_LIB)
        add_dependencies(${target_name} fceux11_rust_build)
        target_link_libraries(${target_name} PRIVATE
            ${FCEUX11_RUST_STATIC_LIB}
        )
    endif()

    if(WIN32)
        target_link_libraries(${target_name} PRIVATE ntdll)
    endif()

    target_include_directories(${target_name} PRIVATE
        ${CMAKE_SOURCE_DIR}/src
        ${CMAKE_SOURCE_DIR}/src/drivers
        ${CMAKE_SOURCE_DIR}/src/drivers/null
    )

    # Headless binaries don't need the Qt scmrev.h escape hatch.
    # But they inherit fceu.cpp → sdl.h → SDL2 via fceux11_core (P2 cleanup).
endfunction()

if(FCEUX11_BUILD_TESTS)
    # Smoke test (Task 1.0)
    fceux11_add_test_executable(fceux11_smoke_test
        f11qa/smoke_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME smoke_test COMMAND fceux11_smoke_test)

    # v2.0.8 C1 (P1) — SRAM flush dispatch test (legs M3/M4/M5,
    # docs/plans/FCEUX11-v2.0.8-批2-崩溃韧性-构建计划.md §二)
    fceux11_add_test_executable(fceux11_sram_flush_test
        f11qa/sram_flush_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME sram_flush_test COMMAND fceux11_sram_flush_test)
    # v2.0.8 r8: this test hung for the full ctest timeout on CI with no
    # output at all (stdout block-buffered, lost with the killed process).
    # The test now carries its own 60 s watchdog (stderr phase markers), so
    # a much shorter ctest timeout is enough to fail fast and still show
    # the phase the run got stuck in.
    set_tests_properties(sram_flush_test PROPERTIES TIMEOUT 180)

    # v2.0.8 C1 (P3) — periodic SRAM flush decision (the wall-clock gating
    # the emulation thread applies each frame).
    fceux11_add_test_executable(fceux11_sram_flush_tick_test
        f11qa/sram_flush_tick_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME sram_flush_tick_test COMMAND fceux11_sram_flush_tick_test)
    set_tests_properties(sram_flush_tick_test PROPERTIES TIMEOUT 180)

    # v2.0.8 C2 (P4) — local crash reporter (legs M6/M7). Writes a real
    # minidump into a temp directory and checks that it is not empty.
    fceux11_add_test_executable(fceux11_crash_dump_test
        f11qa/crash_dump_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME crash_dump_test COMMAND fceux11_crash_dump_test)
    set_tests_properties(crash_dump_test PROPERTIES TIMEOUT 180)

    # v2.0.9 -- one-shot crash reporting (legs C1-C5). Drives the real
    # crash handler in a child process and counts the dumps and summary
    # lines one crash event leaves behind: exactly one of each, and two
    # write_crash_dump() calls must not overwrite each other's dump.
    fceux11_add_test_executable(fceux11_crash_once_test
        f11qa/crash_once_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME crash_once_test COMMAND fceux11_crash_once_test)
    set_tests_properties(crash_once_test PROPERTIES TIMEOUT 180)

    # v2.0.8 C2/C3 O1 (P1) — message-log sink: path derivation and
    # concurrent-write safety (legs O1a/O1b).
    fceux11_add_test_executable(fceux11_log_sink_test
        f11qa/log_sink_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME log_sink_test COMMAND fceux11_log_sink_test)
    set_tests_properties(log_sink_test PROPERTIES TIMEOUT 180)

    # v2.0.8 C2/C3 O2 (P3) — diagnostics report assembly (leg O2a): must be
    # gatherable with no game loaded and must carry the version/base dir.
    fceux11_add_test_executable(fceux11_diagnostics_report_test
        f11qa/diagnostics_report_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME diagnostics_report_test COMMAND fceux11_diagnostics_report_test)
    set_tests_properties(diagnostics_report_test PROPERTIES TIMEOUT 180)

    # Mapper regression tests (Task 1.1)
    fceux11_add_test_executable(fceux11_mapper_load_test
        f11qa/boards/mapper_load_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME mapper_load_test
             COMMAND fceux11_mapper_load_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # v2.0.5 A6 — mapper 210 Namco 175/340 mirroring semantics
    # ($E000 bits 6-7 switch only on N340, with the wiki-verified table;
    # N175 hardwired; mapper 19 untouched; savestate restore hook).
    fceux11_add_test_executable(fceux11_mapper210_mirror_test
        f11qa/boards/mapper210_mirror_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME mapper210_mirror_test
             COMMAND fceux11_mapper210_mirror_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    fceux11_add_test_executable(fceux11_mapper_reset_test
        f11qa/boards/mapper_reset_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME mapper_reset_test
             COMMAND fceux11_mapper_reset_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # v2.0.10 mapper0→Rust P2 — init/power phase lock. A battery entry must
    # land in CartInfo::SaveGame (the only container the battery writer reads),
    # never in Cart::save_games(); see plan §1.4.
    fceux11_add_test_executable(fceux11_mapper0_phase_test
        f11qa/boards/mapper0_phase_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME mapper0_phase_test
             COMMAND fceux11_mapper0_phase_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # v2.0.10 mapper0→Rust P4 — mapper 0 behavioural golden. The parity
    # oracle is the frozen fingerprint captured from the legacy C++ mapper
    # before P4 deleted it (tests/fixtures/golden_mapper0_fingerprint.json).
    fceux11_add_test_executable(fceux11_mapper0_golden_test
        f11qa/boards/mapper0_golden_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME mapper0_golden_test
             COMMAND fceux11_mapper0_golden_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # v2.1.1 datalatch family (mapper 2/3/7/13) P0 — behavioural golden.
    # The parity oracle is the frozen fingerprint captured from the legacy C++
    # implementation before any Rust code exists
    # (tests/fixtures/golden_mapper_latch_fingerprint.json).  The harness is
    # backend-agnostic on purpose: from P2 on, the same binary compares the
    # legacy path and the Rust path against the same fingerprint.
    fceux11_add_test_executable(fceux11_mapper_latch_golden_test
        f11qa/boards/mapper_latch_golden_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME mapper_latch_golden_test
             COMMAND fceux11_mapper_latch_golden_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # mapper Rust P2 — a Rust board init failure must fail the load, and must
    # not poison the next one (R23). The failure is injected through
    # FCEUX11_TEST_MAPPER_INIT_FAIL, which the test arms itself.
    fceux11_add_test_executable(fceux11_mapper_init_failure_test
        f11qa/boards/mapper_init_failure_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME mapper_init_failure_test
             COMMAND fceux11_mapper_init_failure_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # mapper Rust P3-0 前置 A — the 14th op kind (setchr8r). No board uses it
    # until P3 migrates mapper 29, so this drives the executor directly with a
    # hand-built plan instead of leaving the case untested.
    fceux11_add_test_executable(fceux11_mapper_op_setchr8r_test
        f11qa/boards/mapper_op_setchr8r_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME mapper_op_setchr8r_test
             COMMAND fceux11_mapper_op_setchr8r_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # addrlatch framework P1-b — the reset-phase C ABI symbol
    # (fceux11_mapper_reset). No board calls it yet; NROM and datalatch must
    # return an empty plan, and the C++ side must see the symbol through the
    # generated header.
    fceux11_add_test_executable(fceux11_mapper_reset_phase_test
        f11qa/boards/mapper_reset_phase_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME mapper_reset_phase_test
             COMMAND fceux11_mapper_reset_phase_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # addrlatch framework P1-c — handler-id table lock. The addrlatch reader /
    # writer ids reach C++ through the generated header, dispatch through the
    # family Env tables, and an unknown id stays a hard error.
    fceux11_add_test_executable(fceux11_mapper_handler_table_test
        f11qa/boards/mapper_handler_table_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME mapper_handler_table_test
             COMMAND fceux11_mapper_handler_table_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # addrlatch framework P1-d — the shared one-byte dipswitch. Rust owns the
    # byte; C++ registers it with the engine's state table as the "DIPSW"
    # chunk. The observable is the savestate itself.
    fceux11_add_test_executable(fceux11_mapper_dipswitch_state_test
        f11qa/boards/mapper_dipswitch_state_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME mapper_dipswitch_state_test
             COMMAND fceux11_mapper_dipswitch_state_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # addrlatch framework P1-e — the 15th op kind (SetChrMappingWritable).
    # Mapper 227 flips CHR-RAM write protection on every sync; the op takes
    # the chip's current buffer as an input.
    fceux11_add_test_executable(fceux11_mapper_op_setchrmapping_test
        f11qa/boards/mapper_op_setchrmapping_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME mapper_op_setchrmapping_test
             COMMAND fceux11_mapper_op_setchrmapping_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # MMC3 framework expansion P1 (ABI rev 4 -> 5) — capability locks for the
    # new op kinds, handler id 22, cells table + process cells, event entry
    # and hook holder.  No MMC3 board is migrated yet: drive the ABI/executor
    # directly (same pattern as mapper_op_setchr8r_test).
    fceux11_add_test_executable(fceux11_mapper_p1_framework_test
        f11qa/boards/mapper_p1_framework_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME mapper_p1_framework_test
             COMMAND fceux11_mapper_p1_framework_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # Mapper ABI rev 6 freeze (full mapper migration P1-0) -- compile-time
    # signature locks for the seven new entry points, the rev-6 constants,
    # the "not wired" sentinel, and the guard that no C++ file calls a
    # rev-6 entry point yet.  No board is migrated by this test.
    fceux11_add_test_executable(fceux11_mapper_abi_v6_test
        f11qa/boards/mapper_abi_v6_test.cpp
        git_info_stub.cpp
    )
    target_compile_definitions(fceux11_mapper_abi_v6_test PRIVATE
        FCEUX11_REPO_SRC_ROOT="${CMAKE_SOURCE_DIR}/src")
    add_test(NAME mapper_abi_v6_test
             COMMAND fceux11_mapper_abi_v6_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # Mapper ABI rev 6 CPU tick entry (P1-1) -- the entry is wired: a quiet
    # board requests no IRQ, a null context is an error, and the shared bridge
    # helper executes the IRQ decision only when Rust asks for it.
    fceux11_add_test_executable(fceux11_mapper_tick_entry_test
        f11qa/boards/mapper_tick_entry_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME mapper_tick_entry_test
             COMMAND fceux11_mapper_tick_entry_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # Mapper ABI rev 6 expansion-audio entries (P1-2) -- the six entries are
    # wired: a quiet board returns 0 and leaves the buffer untouched, a null
    # context / null buffer is a hard error, and the thin C++ adapter
    # (RustExpansionAudio) forwards to them.
    fceux11_add_test_executable(fceux11_mapper_audio_entry_test
        f11qa/boards/mapper_audio_entry_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME mapper_audio_entry_test
             COMMAND fceux11_mapper_audio_entry_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # P2-2 — vrc6 (mapper 24) on the Rust backend: 11 cells in legacy order
    # (PSG1/PSG2 first), 28-byte mapper-state body vs the legacy golden,
    # write handler 112, CPU tick IRQ, the rev-7 audio clock entry, and the
    # mapper-26 legacy regression smoke.
    fceux11_add_test_executable(fceux11_mapper_vrc6_rust_test
        f11qa/boards/mapper_vrc6_rust_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME mapper_vrc6_rust_test
             COMMAND fceux11_mapper_vrc6_rust_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # P3 batch 1 F47 - mapper 168 behavioural fingerprint captured from the
    # legacy implementation before the migration
    # (tests/fixtures/golden_f47_fingerprint.txt).  The probe header is a
    # listed dependency so a probe edit rebuilds the test target.
    fceux11_add_test_executable(fceux11_mapper_f47_test
        f11qa/boards/mapper_f47_test.cpp
        f11qa/boards/mapper_f47_probe.h
        git_info_stub.cpp
    )
    add_test(NAME mapper_f47_test
             COMMAND fceux11_mapper_f47_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})


    # Mapper ABI rev 6 full-address event + second scanline hook slot (P1-3)
    # -- EVENT_PPU_FULL / EVENT_SCANLINE2 accepted, no 0x1FFF mask on a
    # full-address forward, HookHolder hb2 slot independent from hb.
    fceux11_add_test_executable(fceux11_mapper_event_hook2_test
        f11qa/boards/mapper_event_hook2_test.cpp
        git_info_stub.cpp
    )
    target_compile_definitions(fceux11_mapper_event_hook2_test PRIVATE
        FCEUX11_REPO_SRC_ROOT="${CMAKE_SOURCE_DIR}/src")
    add_test(NAME mapper_event_hook2_test
             COMMAND fceux11_mapper_event_hook2_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # Mapper op kinds 9 / 10 / 13 / 22 / 23 (P1-4) -- SetMirrorW and SetNtaMem
    # are applied instead of refused, CheatRam reaches a cell with an offset,
    # and the two chip-buffer setup kinds map WRAM / cells onto chips; the
    # bridge forwards the context's cell table into the executor Env.
    fceux11_add_test_executable(fceux11_mapper_op_p1_4_test
        f11qa/boards/mapper_op_p1_4_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME mapper_op_p1_4_test
             COMMAND fceux11_mapper_op_p1_4_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # P3 batch 1: op kinds 24 / 25 (chip-selectable PRG16 / PRG32).
    fceux11_add_test_executable(fceux11_mapper_op_prg16r32r_test
        f11qa/boards/mapper_op_prg16r32r_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME mapper_op_prg16r32r_test
             COMMAND fceux11_mapper_op_prg16r32r_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # P3 batch 2 prep: op kind 26 (chip-selectable 2 KiB CHR mapping).
    fceux11_add_test_executable(fceux11_mapper_op_chr2r_test
        f11qa/boards/mapper_op_chr2r_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME mapper_op_chr2r_test
             COMMAND fceux11_mapper_op_chr2r_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # P3 batch 2: op kind 27 (chip-selectable 2 KiB PRG mapping).
    fceux11_add_test_executable(fceux11_mapper_op_prg2r_test
        f11qa/boards/mapper_op_prg2r_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME mapper_op_prg2r_test
             COMMAND fceux11_mapper_op_prg2r_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # MMC3 P2 pilot boards (4 / 165 / 134) — golden bodies, event channels,
    # topology registration and G12 process-cell sharing / second-load leak.
    fceux11_add_test_executable(fceux11_mapper_mmc3_p2_test
        f11qa/boards/mapper_mmc3_p2_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME mapper_mmc3_p2_test
             COMMAND fceux11_mapper_mmc3_p2_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # MMC3 P3/P4 — all 41 Init boards on Rust: registration, 25 golden bodies,
    # custom read handlers, dual-path alternation and UNIF-only sentinels.
    fceux11_add_test_executable(fceux11_mapper_mmc3_p3_test
        f11qa/boards/mapper_mmc3_p3_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME mapper_mmc3_p3_test
             COMMAND fceux11_mapper_mmc3_p3_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # addrlatch P2 — the A class (58 / 59 / 60 / 61 / 92) on the Rust backend.
    # The 16-byte state body is compared byte for byte against the goldens
    # captured from the legacy implementation, and the LATC / DIPSW savestate
    # chunks are pinned.
    fceux11_add_test_executable(fceux11_mapper_addrlatch_golden_test
        f11qa/boards/mapper_addrlatch_golden_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME mapper_addrlatch_golden_test
             COMMAND fceux11_mapper_addrlatch_golden_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # addrlatch P3 — the B/C class against the legacy fingerprint captured
    # before the migration (tests/fixtures/golden_addrlatch_fingerprint.txt).
    fceux11_add_test_executable(fceux11_mapper_addrlatch_fingerprint_test
        f11qa/boards/mapper_addrlatch_fingerprint_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME mapper_addrlatch_fingerprint_test
             COMMAND fceux11_mapper_addrlatch_fingerprint_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # external MMC3 board plan P0 — the 22 board files that had no
    # golden_mapper/*.bin at all, against the behavioural fingerprint
    # captured from the legacy implementation
    # (tests/fixtures/golden_extmmc3_fingerprint.txt).
    fceux11_add_test_executable(fceux11_mapper_extmmc3_fingerprint_test
        f11qa/boards/mapper_extmmc3_fingerprint_test.cpp
        # The probe header carries the board list, the hex address parser and
        # the read-back probes.  It has to be a LISTED dependency: without
        # it ninja does not rebuild the target when only the header
        # changes, and the test silently runs a stale binary (found
        # 2026-12-23: a re-capture "did not take effect" because the
        # binary was from before the header edit).
        f11qa/boards/mapper_extmmc3_probe.h
        git_info_stub.cpp
    )
    add_test(NAME mapper_extmmc3_fingerprint_test
             COMMAND fceux11_mapper_extmmc3_fingerprint_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # mapper 90 P2-1 — the behavioural fingerprint captured from the legacy
    # implementation before the migration (tests/fixtures/
    # golden_mapper90_fingerprint.txt).  The probe header is a listed
    # dependency for the same reason as the extmmc3 probe above.
    fceux11_add_test_executable(fceux11_mapper90_fingerprint_test
        f11qa/boards/mapper90_fingerprint_test.cpp
        f11qa/boards/mapper90_probe.h
        git_info_stub.cpp
    )
    add_test(NAME mapper90_fingerprint_test
             COMMAND fceux11_mapper90_fingerprint_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # F15 P3 batch 1 — the behavioural fingerprint of boards 33 / 48 / 91 /
    # 116 captured from the legacy implementation before the migration
    # (tests/fixtures/golden_f15_fingerprint.txt).  Each board runs in its own
    # child process (the test binary re-executes itself with --child).  The
    # probe header is a listed dependency so a probe edit rebuilds the target.
    fceux11_add_test_executable(fceux11_mapper_f15_test
        f11qa/boards/mapper_f15_test.cpp
        f11qa/boards/mapper_f15_probe.h
        git_info_stub.cpp
    )
    add_test(NAME mapper_f15_test
             COMMAND fceux11_mapper_f15_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # mapper 90 P2-1 — UNIF TEK90 shares Mapper90_Init and therefore the Rust
    # backend.  A synthetic .unf container checks the load/power/read/write
    # path end to end.
    fceux11_add_test_executable(fceux11_mapper90_unif_test
        f11qa/boards/mapper90_unif_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME mapper90_unif_test
             COMMAND fceux11_mapper90_unif_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # mapper family F01 P3 batch 1 — the behavioural fingerprint captured from
    # the legacy implementation before the migration (tests/fixtures/
    # golden_f01_fingerprint.txt).  Each board runs in its own child process.
    fceux11_add_test_executable(fceux11_mapper_f01_test
        f11qa/boards/mapper_f01_test.cpp
        f11qa/boards/mapper_f01_probe.h
        git_info_stub.cpp
    )
    add_test(NAME mapper_f01_test
             COMMAND fceux11_mapper_f01_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # F05 P3 batch 1 — the eight-board behavioural fingerprint (27 / 36 / 41 /
    # 46 / 51 / 53 / 57 / 170) captured from the legacy implementation before
    # migration (tests/fixtures/golden_f05_fingerprint.txt).  Each scene runs in
    # a fresh subprocess; the probe header is a listed dependency.
    fceux11_add_test_executable(fceux11_mapper_f05_test
        f11qa/boards/mapper_f05_test.cpp
        f11qa/boards/mapper_f05_probe.h
        git_info_stub.cpp
    )
    add_test(NAME mapper_f05_test
             COMMAND fceux11_mapper_f05_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # P3 batch 1 F48 — mapper 188 (karaoke) behavioural fingerprint captured
    # from the legacy implementation before the migration
    # (tests/fixtures/golden_f48_fingerprint.txt).  The probe header is a
    # listed dependency for the same reason as the extmmc3 / mapper90 probes.
    fceux11_add_test_executable(fceux11_mapper_f48_test
        f11qa/boards/mapper_f48_test.cpp
        f11qa/boards/mapper_f48_probe.h
        git_info_stub.cpp
    )
    add_test(NAME mapper_f48_test
             COMMAND fceux11_mapper_f48_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # P3 batch 2 worker A anchor gate -- stable keys origF02 / origF06 / origF07.
    # The group test drives every legacy board in its own child process and
    # compares the aggregated steps against tests/fixtures/
    # golden_origF02_fingerprint.txt, golden_origF06_fingerprint.txt and
    # golden_origF07_fingerprint.txt.  The probe header is a listed dependency
    # so a probe edit rebuilds the target.
    fceux11_add_test_executable(fceux11_mapper_p3a_anchor_test
        f11qa/boards/mapper_p3a_anchor_test.cpp
        f11qa/boards/mapper_p3a_anchor_probe.h
        git_info_stub.cpp
    )
    add_test(NAME mapper_p3a_anchor_test
             COMMAND fceux11_mapper_p3a_anchor_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # P3 batch 2 worker A migration gate: direct Rust mapper C ABI assertions
    # for origF02 / origF06 / origF07 (cell tables, power/write/reset/resync
    # plans and the 16-byte snapshot body).
    fceux11_add_test_executable(fceux11_mapper_p3a_migration_test
        f11qa/boards/mapper_p3a_migration_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME mapper_p3a_migration_test
             COMMAND fceux11_mapper_p3a_migration_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # P3 batch 2 anchors (worker B, stable keys origF11 / origF12 / origF14) --
    # behavioural fingerprints captured from the legacy implementation before
    # migration (tests/fixtures/golden_origF11_fingerprint.txt,
    # golden_origF12_fingerprint.txt, golden_origF14_fingerprint.txt).  Each
    # scenario runs in its own child process; the probe header is a listed
    # dependency so a probe edit rebuilds the target.
    fceux11_add_test_executable(fceux11_mapper_p3b_anchor_test
        f11qa/boards/mapper_p3b_anchor_test.cpp
        f11qa/boards/mapper_p3b_anchor_probe.h
        git_info_stub.cpp
    )
    add_test(NAME mapper_p3b_anchor_test
             COMMAND fceux11_mapper_p3b_anchor_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # P3 batch 2 anchor (worker C) — legacy behavioural fingerprints for the
    # stable keys origF19 / origF20 / origF21 / origF40 / origF41 captured
    # from the legacy implementation (worktree HEAD 72fb9e7) before migration
    # (tests/fixtures/golden_origF{19,20,21,40,41}_fingerprint.txt).  Each
    # board / UNIF Init runs in its own child process.  The probe header is a
    # listed dependency so a probe edit rebuilds the target.
    fceux11_add_test_executable(fceux11_mapper_p3c_anchor_test
        f11qa/boards/mapper_p3c_anchor_test.cpp
        f11qa/boards/mapper_p3c_anchor_probe.h
        git_info_stub.cpp
    )
    add_test(NAME mapper_p3c_anchor_test
             COMMAND fceux11_mapper_p3c_anchor_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # P3 batch 2 pilot (origF40 mapper 222 / origF41 mapper 471) against the
    # frozen legacy fingerprints tests/fixtures/golden_origF40_fingerprint.txt
    # and golden_origF41_fingerprint.txt.  Read-only: there is no capture
    # path.  Each board runs in its own child process through the shared
    # mapper_p3c_anchor_probe.h driver, plus a direct Rust mapper C ABI leg.
    # The probe header is a listed dependency so a probe edit rebuilds it.
    fceux11_add_test_executable(fceux11_mapper_p3_pilot_test
        f11qa/boards/mapper_p3_pilot_test.cpp
        f11qa/boards/mapper_p3c_anchor_probe.h
        git_info_stub.cpp
    )
    add_test(NAME mapper_p3_pilot_test
             COMMAND fceux11_mapper_p3_pilot_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # P3 batch 2 worker B direct Rust mapper C ABI gate (origF11 / origF12 /
    # origF14): cell layout, Power/Reset/Resync plans, write branches, the
    # frozen handler ids and the 16-byte snapshot body.
    fceux11_add_test_executable(fceux11_mapper_p3b_migration_test
        f11qa/boards/mapper_p3b_migration_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME mapper_p3b_migration_test
             COMMAND fceux11_mapper_p3b_migration_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # UNIF 装载器专项 P1 — the repo's first .unf fixture and the only test of
    # the UNIF load path. The container is synthesised inside the test.
    fceux11_add_test_executable(fceux11_unif_load_test
        f11qa/boards/unif_load_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME unif_load_test
             COMMAND fceux11_unif_load_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # P3 batch-2 worker D — the seven UNIF-only families (origF03/origF04/
    # origF43/origF44/origF45/origF46/origF49, 18 legacy boards) against the
    # per-family behavioural fingerprints captured from the legacy
    # implementation before migration (tests/fixtures/
    # golden_origFxx_fingerprint.txt).  Each board runs in its own child
    # process; the probe header is a listed dependency so a probe edit
    # rebuilds the test target.
    fceux11_add_test_executable(fceux11_mapper_p3d_anchor_test
        f11qa/boards/mapper_p3d_anchor_test.cpp
        f11qa/boards/mapper_p3d_anchor_probe.h
        git_info_stub.cpp
    )
    add_test(NAME mapper_p3d_anchor_test
             COMMAND fceux11_mapper_p3d_anchor_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # P3 batch-2 worker D migration gate for origF03 (8 UNIF-only boards,
    # 617..=624): the Rust state machine and bridge wiring through the direct
    # Rust mapper C ABI (create / cells / power / write / reset / resync /
    # snapshot).  The unchanged behavioural fingerprints live in
    # mapper_p3d_anchor_test.
    fceux11_add_test_executable(fceux11_mapper_p3d_migration_test
        f11qa/boards/mapper_p3d_migration_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME mapper_p3d_migration_test
             COMMAND fceux11_mapper_p3d_migration_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # P3 batch 2 worker C migration gate (origF19/F20/F21/F40/F41/F43/F44/
    # F45/F46/F49): every board runs in its own child process through the
    # shared mapper_p3c_anchor_probe.h / mapper_p3d_anchor_probe.h drivers
    # and is compared against the frozen legacy fingerprints, plus a direct
    # Rust mapper C ABI leg per migrated family.  Read-only: no capture path.
    fceux11_add_test_executable(fceux11_mapper_p3c_migration_test
        f11qa/boards/mapper_p3c_migration_test.cpp
        f11qa/boards/mapper_p3c_anchor_probe.h
        f11qa/boards/mapper_p3d_anchor_probe.h
        git_info_stub.cpp
    )
    add_test(NAME mapper_p3c_migration_test
             COMMAND fceux11_mapper_p3c_migration_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})


    # P1-5a -- the UNIF board table end to end: every name of the C++ loader
    # table resolves in the Rust table, the Rust board code of each migrated
    # board equals the registry number its Init resolves to (sentinels
    # included), and the Rust-covered count is the frozen 63.
    fceux11_add_test_executable(fceux11_mapper_unif_table_test
        f11qa/boards/mapper_unif_table_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME mapper_unif_table_test
             COMMAND fceux11_mapper_unif_table_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # ROM regression test (v0.2.15 / v0.3.0) — migrated to Rust
    # (f11qa_rom_regression_runner, Task 1 / C-2). The C++ harness
    # rom_regression_test.cpp was deleted after Rust parity: 12 shared
    # ROMs byte-identical, plus the Rust harness fixes the C++ parser's
    # first-entry baseline miss (nrom was never verified in C++).
    # CTest entry: rom_regression_rust_smoke (defined below).

    # v0.3.3 — tl::expected API tests
    fceux11_add_test_executable(fceux11_expected_api_test
        f11qa/expected_api_test.cpp
        git_info_stub.cpp
        ${CMAKE_SOURCE_DIR}/src/utils/fceu11_expected.cpp
    )
    add_test(NAME expected_api_test
             COMMAND fceux11_expected_api_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # v0.3.8 — FCEU_ENUM_CLASS_BITFLAGS macro tests.
    # Header-only / pure-C++ test: no engine link, no NES core init.
    # Uses a standalone add_executable rather than
    # fceux11_add_test_executable to skip the heavy engine link.
    add_executable(fceux11_enum_class_bitflags_test
        f11qa/enum_class_bitflags_test.cpp
    )
    target_include_directories(fceux11_enum_class_bitflags_test PRIVATE
        ${CMAKE_SOURCE_DIR}/src)
    add_test(NAME enum_class_bitflags_test
             COMMAND fceux11_enum_class_bitflags_test)

    # v0.3.15 PHASE-2: i18n regression test (coverage + simp/trad + widget
    # retranslateUi/changeEvent/keyPress static-analysis gate). Standalone
    # executable — does not link fceux11_drivers_qt (which would pull in
    # the full Qt application and require a display server / OpenGL ctx
    # to construct). The test reads .ts files and source files only.
    add_executable(fceux11_i18n_regression_test
        f11qa/i18n_regression_test.cpp
    )
    target_include_directories(fceux11_i18n_regression_test PRIVATE
        ${CMAKE_SOURCE_DIR})
    add_test(NAME i18n_regression_test
             COMMAND fceux11_i18n_regression_test
             WORKING_DIRECTORY ${CMAKE_SOURCE_DIR})

    # v1.2 Census §2.2 — facade wiring test. Pure compile/link check;
    # does not call fceu11::Initialize() so it can run without a Qt event
    # loop. Verifies that every accessor returns a reference whose address
    # matches the underlying extern symbol, and that global_state() is a
    # true singleton.
    fceux11_add_test_executable(fceux11_core_state_test
        f11qa/core_state_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME core_state_test
             COMMAND fceux11_core_state_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # v2.0.5 r12 (S9.23 V15) - movie record/playback round-trip regression.
    # Tier 1: a minimal MovieData dumped to a temp file must start with the
    # FM2 text header and contain non-zero bytes (locks the fseek(mem,0,0)
    # read-back fix in MovieData::dump, src/movie_fm2.cpp). Tier 2: record
    # N frames from power-on on a fixture ROM, stop, replay, and compare
    # per-frame XBuf hashes against a live run.
    fceux11_add_test_executable(fceux11_movie_roundtrip_test
        core/movie_roundtrip_test.cpp
        git_info_stub.cpp
    )
    # v2.0.5 r14: explicit TIMEOUT. ctest's default per-test timeout is
    # 1500 s, which is why the CI hang of 2026-11-17 cost 25 minutes of
    # runner time with no diagnostic output at all. The test carries its own
    # 60 s in-process watchdog (stderr stage markers + exit code 3), so 300 s
    # is a generous outer bound that only exists to cap the blast radius if
    # that watchdog ever fails to fire.
    add_test(NAME movie_roundtrip_test
             COMMAND fceux11_movie_roundtrip_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})
    set_tests_properties(movie_roundtrip_test PROPERTIES TIMEOUT 300)

    # v2.0.5 (PERF-02) - the audio sink contract when no device is open.
    # Owner's report 2026-11-18: powering the USB speaker off (no sound card)
    # made a loaded ROM appear frozen with a dead keyboard, because WriteSound
    # spun ~1 s per call waiting for a callback that does not exist.
    fceux11_add_test_executable(fceux11_sound_no_device_test
        core/sound_no_device_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME sound_no_device_test
             COMMAND fceux11_sound_no_device_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})
    set_tests_properties(sound_no_device_test PROPERTIES TIMEOUT 120)

    # v2.0.5 A7-1 - MMC5 power-on defaults lock (plan section 3, A7-1).
    # GenMMC5Power must start CHRBanksA / CHRBanksB / NTAMirroring / NTFill /
    # ATFill at 0 (upstream FCEUX 2.8.0 agreement; this fork used 0xFF). The
    # five symbols are file-static in src/boards/mmc5.cpp, so the test reads
    # them through the uncompressed level-0 savestate stream (SFMDATA tags
    # CHRA / CHRB / NTAM / NTFL / ATFL) right after load_rom triggers
    # PowerNES, with zero emulated frames.
    fceux11_add_test_executable(fceux11_mmc5_power_defaults_test
        core/mmc5_power_defaults_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME mmc5_power_defaults_test
             COMMAND fceux11_mmc5_power_defaults_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # -------------------------------------------------------------------------
    # v1.1 Sentinel — core unit-test skeleton (§1.1).
    # Each test file has ≥ 10 cases; together they constitute the
    # regression net for the v1.3-v1.6 objectification work.
    # -------------------------------------------------------------------------
    fceux11_add_test_executable(fceux11_cpu_test
        f11qa/core/cpu_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME cpu_test
             COMMAND fceux11_cpu_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    fceux11_add_test_executable(fceux11_ppu_test
        f11qa/core/ppu_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME ppu_test
             COMMAND fceux11_ppu_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    fceux11_add_test_executable(fceux11_apu_test
        f11qa/core/apu_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME apu_test
             COMMAND fceux11_apu_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # kgmqa-121 — APU frame-counter cycle-exact lock tests (A2 baseline).
    # Per-cycle driver: FCEU_SoundCPUHook(1) each cycle, no Emulate;
    # characterization baseline for the A2 batch-stepping work item.
    fceux11_add_test_executable(fceux11_apu_frame_timing_test
        f11qa/core/apu_frame_timing_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME apu_frame_timing_test
             COMMAND fceux11_apu_frame_timing_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})
    # CI 114390042265: without the vcpkg PATH injection below, this binary
    # launched with no usable DLL set on the runner and sat alive (no output)
    # until the 1500s default timeout killed it. Local runs never saw this
    # because the dev session prepends the vcpkg bin dir to PATH manually.
    # Explicit short TIMEOUT so any future launch pathology fails in minutes.
    set_tests_properties(apu_frame_timing_test PROPERTIES TIMEOUT 300)

    fceux11_add_test_executable(fceux11_bus_test
        f11qa/core/bus_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME bus_test
             COMMAND fceux11_bus_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # D9 / kgmqa-107 chain — SNES mouse protocol lock tests. Drives
    # FCEU_InitSNESMouse() through the INPUTC interface directly (no ROM);
    # asserts the report byte stream (signature alternation, 6-bit
    # magnitude + overflow, sensitivity x1/x2/x4). No savestate roundtrip:
    # A5 was withdrawn (would drift the frozen savestate baselines).
    fceux11_add_test_executable(fceux11_input_snesmouse_test
        f11qa/core/input_snesmouse_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME input_snesmouse_test
             COMMAND fceux11_input_snesmouse_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})
    # Same CI-launch pathology as apu_frame_timing_test above; see that note.
    set_tests_properties(input_snesmouse_test PROPERTIES TIMEOUT 300)

    # v2.0.4 V6 — Famicom microphone protocol lock tests (kgmqa-108 chain).
    # Loads fixtures/nestest.nes so PowerNES installs the $4016/$4017 read
    # handler (JPRead), then asserts the level-read mic report on $4016 D2:
    # pressed=1 on EVERY read (no per-read toggle), released=0, the
    # controller-I shift sequence untouched, $4017 never carries the bit,
    # P1-side Start never produces it (P2-only peripheral), and the
    # replaceP2StartWithMicrophone gate (P2 Start key mapping, preserved).
    # Mutation legs are documented at the top of the test file.
    fceux11_add_test_executable(fceux11_input_famicom_mic_test
        f11qa/input_famicom_mic_test.cpp
        git_info_stub.cpp
    )
    # v2.0.4 r14: this target's LTCG link CRASHES on MSVC 14.51 (link.exe
    # exits -1 with no LNK message, leaving a 2 MiB unusable .exe -- the same
    # "c2.dll materialises a bogus 2 MB image" family that src/bus.cpp and
    # src/ppu_sprite_lut.cpp already dodge with /GL-).  Reproduced twice on
    # this machine (ninja step 47/48 of a plain `cmake --build build`).
    # Remedy = the repo's existing precedent: compile the offending
    # translation unit without whole-program optimisation.  The libraries it
    # links stay /GL, so the linker still runs LTCG for them -- the crash is
    # in this TU's own IL, and the test target is the only consumer.
    set_source_files_properties(${CMAKE_CURRENT_SOURCE_DIR}/f11qa/input_famicom_mic_test.cpp
        PROPERTIES COMPILE_FLAGS "/GL-")
    add_test(NAME input_famicom_mic_test
             COMMAND fceux11_input_famicom_mic_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})
    set_tests_properties(input_famicom_mic_test PROPERTIES TIMEOUT 300)

    fceux11_add_test_executable(fceux11_mapper_core_test
        f11qa/core/mapper_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME mapper_core_test
             COMMAND fceux11_mapper_core_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    fceux11_add_test_executable(fceux11_savestate_core_test
        f11qa/core/savestate_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME savestate_core_test
             COMMAND fceux11_savestate_core_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # v1.5 Prism §5.3 — visual frame-diff regression test.
    # Loads each ROM, runs N frames, snapshots the 256x240 visible XBuf,
    # and memcmp's against fixtures/golden_frames/<rom>.xbuf. 0-pixel
    # tolerance — any PPU drift fails the test suite immediately.
    fceux11_add_test_executable(fceux11_ppu_frame_diff_test
        core/ppu_frame_diff_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME ppu_frame_diff_test
             COMMAND fceux11_ppu_frame_diff_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # v1.6 Resonance — audio WAV diff regression test.
    # Loads each ROM, runs N frames, captures the 16-bit mono sound buffer,
    # and memcmp's against fixtures/golden_wav/<rom>.wav. 0-sample tolerance.
    fceux11_add_test_executable(fceux11_apu_wav_diff_test
        core/apu_wav_diff_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME apu_wav_diff_test
             COMMAND fceux11_apu_wav_diff_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # v2.0.2 A5 — audio WAV diff regression test, HIGH-QUALITY path.
    # Companion of apu_wav_diff_test: FCEUI_Sound(48000) + SetSoundQuality(1)
    # after LoadGame reaches the FSettings.soundq >= 1 branch of
    # FlushEmulateSound (HQ channel renderers + WaveHi dequant + the
    # 484-tap NeoFilterSound FIR that A5 SIMD targets). Captures BOTH an
    # int16 WAV (kgmqa-024 format, 48000 Hz) and a raw int32 mix-buffer
    # dump, memcmp'd against fixtures/golden_wav_hq/<rom>.{wav,pcm32}.
    # 0-sample tolerance. VERIFY is the default; goldens missing -> red.
    fceux11_add_test_executable(fceux11_apu_wav_hq_diff_test
        core/apu_wav_hq_diff_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME apu_wav_hq_diff_test
             COMMAND fceux11_apu_wav_hq_diff_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # v1.7 Cartograph §6.2 — Cart class surface tests.
    # Phase A skeleton: 12 [SKIP] tests that compile + link. Phase E/F
    # will fill in real assertions for Cart lifecycle, MirrorMode enum,
    # install_expansion_audio, save/load hooks.
    fceux11_add_test_executable(fceux11_cart_class_test
        f11qa/core/cart_class_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME cart_class_test
             COMMAND fceux11_cart_class_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # v1.7 Cartograph §6.3 — mapper state byte-diff regression test.
    # Loads each ROM, runs N frames, captures Cart::save_mapper_state()
    # output, memcmp's against fixtures/golden_mapper/<rom>.bin.
    # v1.10 Cryptex Task 4 — FDS runtime + Bad ROM detection test
    fceux11_add_test_executable(fceux11_fds_load_test
        f11qa/core/fds_load_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME fds_load_test
             COMMAND fceux11_fds_load_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # v1.11 Bridge PHASE B — DriverCallbacks scaffolding test (§10.2 / §7.1)
    # Verifies g_driver() singleton + register_driver() + POD contract.
    # Headless: does not call fceu11::Initialize() — tests the interface
    # surface, not engine integration.
    fceux11_add_test_executable(fceux11_driver_callbacks_test
        f11qa/core/driver_callbacks_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME driver_callbacks_test
             COMMAND fceux11_driver_callbacks_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # v1.11 Bridge Phase H — core/driver boundary regression test.
    # Validates mutex.h pImpl (no Qt leak) + driver.h removal invariants.
    fceux11_add_test_executable(fceux11_core_driver_boundary_test
        f11qa/core/core_driver_boundary_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME core_driver_boundary_test
             COMMAND fceux11_core_driver_boundary_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # hotfix2 P0-1: byte-for-byte equivalence test for the new
    # two-stage sprite decode LUT vs. the original 8×if shift chain.
    fceux11_add_test_executable(fceux11_ppu_rendering_lut_test
        f11qa/ppu_rendering_lut_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME ppu_rendering_lut_test
             COMMAND fceux11_ppu_rendering_lut_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # hotfix2 Phase C — atomic byte-pattern fill, SPRB layout
    # invariants, pshift storage width. Pure byte-level tests
    # (<1s runtime) that gate every CI cycle against the strict-
    # aliasing UB removal in P2-1 and the SPRB retyping in P2-3.
    fceux11_add_test_executable(fceux11_ppu_phase_c_test
        f11qa/ppu_phase_c_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME ppu_phase_c_test
             COMMAND fceux11_ppu_phase_c_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # hotfix2 Phase D — P3 cleanup invariants: constexpr bitrev LUT
    # involution / coverage; InputScanlineHook nullptr contract;
    # vnapage 4-slot distinct-pointer contract. Pure byte-level
    # tests (<1s) that gate the cleanup PRs without needing a
    # full PPU / mapper exercise.
    fceux11_add_test_executable(fceux11_ppu_phase_d_test
        f11qa/ppu_phase_d_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME ppu_phase_d_test
             COMMAND fceux11_ppu_phase_d_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # v1.1 Sentinel §1.2 — golden savestate regression test.
    # The .fc0 binary files are NOT generated by the build (the source
    # ROMs in tests/fixtures/*.nes are the canonical input). To bootstrap
    # the goldens, run:
    #   fceux11_golden_savestate_test --generate
    # once, then commit the produced .fc0 files and updated index.
    #
    # v1.17 Task 2 决策 #② (2026-08-08): the source `cpp` moves into
    # `tests/f11qa/` (F11QA C++ asset集中落点) but the `.fc0` data
    # + golden_index.json stay under fixtures/golden/ (data stays where
    # other fixtures are; WORKING_DIRECTORY is still tests/, so the
    # manifest paths keep resolving without rewriting).
    fceux11_add_test_executable(fceux11_golden_savestate_test
        f11qa/golden_savestate_test.cpp
        git_info_stub.cpp
    )
    # v1.17: now that the source lives in tests/f11qa/, test_helpers.h
    # is reachable via the parent-include path wired in
    # fceux11_add_test_executable — no explicit include needed.
    target_include_directories(fceux11_golden_savestate_test PRIVATE
        ${CMAKE_SOURCE_DIR}/tests/f11qa/core
    )
    add_test(NAME golden_savestate_test
             COMMAND fceux11_golden_savestate_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # v1.1 Sentinel §1.3 — bench tolerance test.
    # Default baseline is benchmarks/baseline_v1.0.json; override with
    # FCEUX11_BENCH_BASELINE=<path>. Run with --generate to write a
    # host-local baseline (not committed).
    fceux11_add_test_executable(fceux11_bench_tolerance_test
        f11qa/benchmarks/bench_tolerance_test.cpp
        git_info_stub.cpp
    )
    # v1.2 Census: benchmarks/bench_tolerance_test is one directory deep;
    # needs tests/f11qa/core in the include path to reach test_helpers.h.
    target_include_directories(fceux11_bench_tolerance_test PRIVATE
        ${CMAKE_SOURCE_DIR}/tests/f11qa/core
    )
    add_test(NAME bench_tolerance_test
             COMMAND fceux11_bench_tolerance_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})
    # v1.4: wall-clock perf benchmarks are advisory on shared CI runners.
    # Inter-runner variance on GitHub Actions (20%+) dwarfs the 2.5%
    # tolerance, so gating the build on them produces flaky failures
    # unrelated to code changes. The "perf" label lets CI exclude this
    # test from the gating ctest run (`ctest -LE perf`) and run it as a
    # continue-on-error advisory step that still reports the numbers.
    set_tests_properties(bench_tolerance_test PROPERTIES LABELS "perf")

    # v0.3.15.x PHASE-4: TypedConfig<T> unit test. Constructs an
    # in-memory QSettings backend via a unique organisation name so
    # the test cannot clobber the user's real fceux11.ini. The
    # test links Core (QSettings, QCoreApplication) but not
    # Widgets/Gui, so it remains headless-runnable on CI.
    find_package(Qt6 REQUIRED COMPONENTS Core)
    add_executable(fceux11_config_store_test
        f11qa/config_store_test.cpp
    )
    target_link_libraries(fceux11_config_store_test PRIVATE
        Qt6::Core)
    target_include_directories(fceux11_config_store_test PRIVATE
        ${CMAKE_SOURCE_DIR}/src
        ${CMAKE_SOURCE_DIR}/src/drivers)
    add_test(NAME config_store_test
             COMMAND fceux11_config_store_test
             WORKING_DIRECTORY ${CMAKE_SOURCE_DIR})

    # hotfix4 T-1: menu wiring static gate. Catches D-1 / D-11-v1 class
    # bugs where a SLOT() name is wrong or the corresponding method is
    # declared outside a `slots:` section (MOC silently ignores it).
    # Headless, zero-third-party-deps Python3 script. Skipped if Python3
    # interpreter is unavailable on this machine (CI parity).
    find_package(Python3 COMPONENTS Interpreter)
    if(Python3_Interpreter_FOUND)
        add_test(NAME menu_slot_check
            COMMAND ${Python3_EXECUTABLE}
                ${CMAKE_SOURCE_DIR}/scripts/check_menu_slots.py
                ${CMAKE_SOURCE_DIR}
            WORKING_DIRECTORY ${CMAKE_SOURCE_DIR})
    endif()

    # -------------------------------------------------------------------------
    # v0.3.6.5 / v0.3.14 — Windows test runtime PATH injection
    # MSVC ASan-instrumented binaries dynamically import
    # clang_rt.asan_dynamic-x86_64.dll from the MSVC toolchain bin
    # directory. All Windows test executables dynamically import vcpkg
    # DLLs (Qt6Core/SDL2/etc or their `d` debug variants). Without these
    # directories on PATH, every test exits with STATUS_DLL_NOT_FOUND
    # (0xc0000135) before main() runs. The PATH injection is therefore
    # required on Win32 regardless of sanitizer settings.
    # -------------------------------------------------------------------------
    if(WIN32)
        file(TO_NATIVE_PATH
             "${CMAKE_SOURCE_DIR}/vcpkg_installed/x64-windows/bin"
             _FCEUX11_VCPKG_REL_BIN_NATIVE)
        file(TO_NATIVE_PATH
             "${CMAKE_SOURCE_DIR}/vcpkg_installed/x64-windows/debug/bin"
             _FCEUX11_VCPKG_DBG_BIN_NATIVE)

        if(FCEUX11_ASAN OR FCEUX11_UBSAN)
            get_filename_component(_FCEUX11_MSVC_BIN_DIR
                                   "${CMAKE_CXX_COMPILER}" DIRECTORY)
            file(TO_NATIVE_PATH "${_FCEUX11_MSVC_BIN_DIR}"
                                _FCEUX11_MSVC_BIN_NATIVE)
            set(_FCEUX11_TEST_PATH_MODIFICATIONS
                "PATH=path_list_prepend:${_FCEUX11_MSVC_BIN_NATIVE};PATH=path_list_prepend:${_FCEUX11_VCPKG_REL_BIN_NATIVE};PATH=path_list_prepend:${_FCEUX11_VCPKG_DBG_BIN_NATIVE}")
            message(STATUS
                "FCEUX11 tests: PATH prepended for sanitizer runtime — "
                "${_FCEUX11_MSVC_BIN_NATIVE}; ${_FCEUX11_VCPKG_REL_BIN_NATIVE}; ${_FCEUX11_VCPKG_DBG_BIN_NATIVE}")
        else()
            set(_FCEUX11_TEST_PATH_MODIFICATIONS
                "PATH=path_list_prepend:${_FCEUX11_VCPKG_REL_BIN_NATIVE};PATH=path_list_prepend:${_FCEUX11_VCPKG_DBG_BIN_NATIVE}")
            message(STATUS
                "FCEUX11 tests: PATH prepended for vcpkg runtime — "
                "${_FCEUX11_VCPKG_REL_BIN_NATIVE}; ${_FCEUX11_VCPKG_DBG_BIN_NATIVE}")
        endif()

        set_tests_properties(
            smoke_test mapper_load_test mapper210_mirror_test mapper_reset_test
            mmc5_power_defaults_test
            expected_api_test
            enum_class_bitflags_test config_store_test
            core_state_test
            movie_roundtrip_test
            sound_no_device_test
            cpu_test ppu_test apu_test bus_test mapper_core_test
        savestate_core_test golden_savestate_test bench_tolerance_test
        ppu_frame_diff_test apu_wav_diff_test apu_wav_hq_diff_test
        apu_frame_timing_test input_snesmouse_test input_famicom_mic_test
        cart_class_test fds_load_test
        driver_callbacks_test core_driver_boundary_test
        ppu_rendering_lut_test ppu_phase_c_test ppu_phase_d_test
        PROPERTIES ENVIRONMENT_MODIFICATION
                "${_FCEUX11_TEST_PATH_MODIFICATIONS}"
        )
    endif()

    # hotfix3 D-1 — PixBufPool unit test. Pure byte-level tests (<1s)
    # that gate the dynamic-allocation refactor without needing a full
    # Qt viewer exercise. Tests cover:
    #   - resize() strides (slot(i+1) - slot(i) == ncol*nrow)
    #   - clear() only zeros the active area, not the full capacity
    #   - bytes() reports ncol*nrow*NES_VIDEO_BUFLEN*sizeof(uint32_t)
    # No __QT_DRIVER__ needed: the test directly instantiates PixBufPool
    # without involving nes_shm_t or the Qt driver.
    fceux11_add_test_executable(fceux11_pixbuf_pool_test
        f11qa/pixbuf_pool_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME pixbuf_pool_test
             COMMAND fceux11_pixbuf_pool_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})
    if(WIN32)
        set_tests_properties(pixbuf_pool_test PROPERTIES ENVIRONMENT_MODIFICATION
                "${_FCEUX11_TEST_PATH_MODIFICATIONS}")
    endif()

    # v2.0.4 V19 — GUID parse-failure zeroing (C++ half). Pure utils+Rust
    # calls (FCEU_Guid::fromString); no core init, no fixtures. Registered
    # below the shared PATH block above, so it carries its own
    # ENVIRONMENT_MODIFICATION (same pattern as pixbuf_pool_test).
    # Mutation legs are documented at the bottom of the test file.
    fceux11_add_test_executable(fceux11_guid_test
        f11qa/utils/guid_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME guid_test
             COMMAND fceux11_guid_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})
    if(WIN32)
        set_tests_properties(guid_test PROPERTIES ENVIRONMENT_MODIFICATION
                "${_FCEUX11_TEST_PATH_MODIFICATIONS}")
    endif()

    # v2.0.4 V16 — StringToBytes "0X"-prefix byte count (hex over-read,
    # upstream issue #857 / commit 683c3f0). Pure utils calls (StringToBytes
    # only); no core init, no fixtures. Registered with its own
    # ENVIRONMENT_MODIFICATION, same pattern as guid_test above. Gate count
    # grows 38 -> 39. Mutation legs are documented at the bottom of the
    # test file.
    fceux11_add_test_executable(fceux11_xstring_test
        f11qa/utils/xstring_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME xstring_test
             COMMAND fceux11_xstring_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})
    if(WIN32)
        set_tests_properties(xstring_test PROPERTIES ENVIRONMENT_MODIFICATION
                "${_FCEUX11_TEST_PATH_MODIFICATIONS}")
    endif()

    # v2.0.5 (A1) — audio device probe gate.  The defect was KillSound()
    # joining the probe thread on the GUI thread (up to a full probe of window
    # freeze); the fix lives in src/drivers/Qt/audio_probe_gate.cpp, which is
    # pure std so this lock needs no core, no Qt and no SDL -- two translation
    # units, seconds to build.  Gate count grows 45 -> 46.
    add_executable(fceux11_audio_probe_test
        f11qa/audio/audio_probe_gate_test.cpp
        ${CMAKE_SOURCE_DIR}/src/drivers/Qt/audio_probe_gate.cpp
    )
    target_include_directories(fceux11_audio_probe_test PRIVATE
        ${CMAKE_SOURCE_DIR}/src/drivers
    )
    add_test(NAME audio_probe_gate_test
             COMMAND fceux11_audio_probe_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # v2.0.5 (stall) — the "device open but not draining" half of the same
    # family: the ring-full wait is bounded to one frame and then latched, so a
    # stalled sink costs silence instead of ~1 fps.  Header-only policy, one
    # translation unit, no SDL/Qt/core.  Gate count grows 46 -> 47.
    add_executable(fceux11_audio_sink_wait_test
        f11qa/audio/sink_wait_test.cpp
    )
    target_include_directories(fceux11_audio_sink_wait_test PRIVATE
        ${CMAKE_SOURCE_DIR}/src/drivers
    )
    add_test(NAME audio_sink_wait_test
             COMMAND fceux11_audio_sink_wait_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # v2.0.5 (A3) — scoped SDL_AUDIODRIVER fallback.  The fallback loop used
    # to leave SDL_AUDIODRIVER set for the life of the process, so the default
    # (WASAPI) path was never tried again after one fallback -- a sound card
    # that came back stayed silent until restart.  Header-only policy plus one
    # source guard on sdl-sound.cpp, no SDL/Qt/core.  Gate count grows 47 -> 48.
    add_executable(fceux11_audio_driver_fallback_test
        f11qa/audio/driver_fallback_test.cpp
    )
    target_include_directories(fceux11_audio_driver_fallback_test PRIVATE
        ${CMAKE_SOURCE_DIR}/src/drivers
    )
    add_test(NAME audio_driver_fallback_test
             COMMAND fceux11_audio_driver_fallback_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # v2.0.5 (stage 3) — GBA throttle base-rate reset guard.  The session flip
    # used to be detected only inside the GBA branch, so a GBA session ending
    # never cleared the throttle override and every later NES session was
    # paced 0.618% slow.  Pure source guard on fceuWrapper.cpp, no linking.
    # Gate count grows 48 -> 49.
    add_executable(fceux11_gba_throttle_reset_guard_test
        f11qa/driver/gba_throttle_reset_guard_test.cpp
    )
    add_test(NAME gba_throttle_reset_guard_test
             COMMAND fceux11_gba_throttle_reset_guard_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # -------------------------------------------------------------------------
    # v0.3.0 — Performance baseline benchmarks (Google Benchmark preferred)
    # -------------------------------------------------------------------------
    find_package(benchmark CONFIG QUIET)
    if(benchmark_FOUND)
        message(STATUS "Google Benchmark found — building benchmark targets")
        add_executable(fceux11_bench_ppu_render f11qa/benchmark/ppu_render_bench.cpp git_info_stub.cpp)
        target_link_libraries(fceux11_bench_ppu_render PRIVATE
            fceux11_drivers_qt fceux11_drivers_common fceux11_core fceux11_boards fceux11_utils
            benchmark::benchmark
        )
        target_include_directories(fceux11_bench_ppu_render PRIVATE ${CMAKE_SOURCE_DIR}/src ${CMAKE_SOURCE_DIR}/src/drivers)
        # v0.3.9: see comment in fceux11_add_test_executable — bench
        # targets also need __QT_DRIVER__ to bypass the version.h
        # scmrev.h include (pre-existing build infrastructure gap).
        target_compile_definitions(fceux11_bench_ppu_render PRIVATE __QT_DRIVER__)
        if(WIN32)
            target_link_libraries(fceux11_bench_ppu_render PRIVATE ntdll)
        endif()

        add_executable(fceux11_bench_x6502_exec f11qa/benchmark/x6502_exec_bench.cpp git_info_stub.cpp)
        target_link_libraries(fceux11_bench_x6502_exec PRIVATE
            fceux11_drivers_qt fceux11_drivers_common fceux11_core fceux11_boards fceux11_utils
            benchmark::benchmark
        )
        target_include_directories(fceux11_bench_x6502_exec PRIVATE ${CMAKE_SOURCE_DIR}/src ${CMAKE_SOURCE_DIR}/src/drivers)
        target_compile_definitions(fceux11_bench_x6502_exec PRIVATE __QT_DRIVER__)
        if(WIN32)
            target_link_libraries(fceux11_bench_x6502_exec PRIVATE ntdll)
        endif()

        add_executable(fceux11_bench_apu_mix f11qa/benchmark/apu_mix_bench.cpp git_info_stub.cpp)
        target_link_libraries(fceux11_bench_apu_mix PRIVATE
            fceux11_drivers_qt fceux11_drivers_common fceux11_core fceux11_boards fceux11_utils
            benchmark::benchmark
        )
        target_include_directories(fceux11_bench_apu_mix PRIVATE ${CMAKE_SOURCE_DIR}/src ${CMAKE_SOURCE_DIR}/src/drivers)
        target_compile_definitions(fceux11_bench_apu_mix PRIVATE __QT_DRIVER__)
        if(WIN32)
            target_link_libraries(fceux11_bench_apu_mix PRIVATE ntdll)
        endif()

        # P1-1: mapper CPU tick entry micro-benchmark (per-instruction cost).
        add_executable(fceux11_bench_mapper_tick f11qa/benchmark/mapper_tick_bench.cpp git_info_stub.cpp)
        target_link_libraries(fceux11_bench_mapper_tick PRIVATE
            fceux11_drivers_qt fceux11_drivers_common fceux11_core fceux11_boards fceux11_utils
            benchmark::benchmark
        )
        target_include_directories(fceux11_bench_mapper_tick PRIVATE ${CMAKE_SOURCE_DIR}/src ${CMAKE_SOURCE_DIR}/src/drivers)
        target_compile_definitions(fceux11_bench_mapper_tick PRIVATE __QT_DRIVER__)
        if(WIN32)
            target_link_libraries(fceux11_bench_mapper_tick PRIVATE ntdll)
        endif()

        # v1.14 Anvil §14.1 — APU frame benchmark
        add_executable(fceux11_bench_apu_frame f11qa/benchmark/apu_frame_bench.cpp git_info_stub.cpp)
        target_link_libraries(fceux11_bench_apu_frame PRIVATE
            fceux11_drivers_qt fceux11_drivers_common fceux11_core fceux11_boards fceux11_utils
            benchmark::benchmark
        )
        target_include_directories(fceux11_bench_apu_frame PRIVATE ${CMAKE_SOURCE_DIR}/src ${CMAKE_SOURCE_DIR}/src/drivers)
        target_compile_definitions(fceux11_bench_apu_frame PRIVATE __QT_DRIVER__)
        if(WIN32)
            target_link_libraries(fceux11_bench_apu_frame PRIVATE ntdll)
        endif()

        # v1.14 Anvil §14.1 — Bus dispatch benchmark
        add_executable(fceux11_bench_bus_dispatch f11qa/benchmark/bus_dispatch_bench.cpp git_info_stub.cpp)
        target_link_libraries(fceux11_bench_bus_dispatch PRIVATE
            fceux11_drivers_qt fceux11_drivers_common fceux11_core fceux11_boards fceux11_utils
            benchmark::benchmark
        )
        target_include_directories(fceux11_bench_bus_dispatch PRIVATE ${CMAKE_SOURCE_DIR}/src ${CMAKE_SOURCE_DIR}/src/drivers)
        target_compile_definitions(fceux11_bench_bus_dispatch PRIVATE __QT_DRIVER__)
        if(WIN32)
            target_link_libraries(fceux11_bench_bus_dispatch PRIVATE ntdll)
        endif()
    else()
        message(STATUS "Google Benchmark not found — building standalone benchmark executables")
        fceux11_add_test_executable(fceux11_bench_ppu_render    f11qa/benchmark/ppu_render_bench.cpp    git_info_stub.cpp)
        fceux11_add_test_executable(fceux11_bench_x6502_exec    f11qa/benchmark/x6502_exec_bench.cpp    git_info_stub.cpp)
        fceux11_add_test_executable(fceux11_bench_apu_mix       f11qa/benchmark/apu_mix_bench.cpp       git_info_stub.cpp)
        fceux11_add_test_executable(fceux11_bench_apu_frame     f11qa/benchmark/apu_frame_bench.cpp     git_info_stub.cpp)
        fceux11_add_test_executable(fceux11_bench_bus_dispatch  f11qa/benchmark/bus_dispatch_bench.cpp  git_info_stub.cpp)
    endif()

    # v0.3.11 Phase-2 SIMD probe — standalone, build-only, not registered as CTest.
    add_executable(fceux11_ppu_simd_probe_scalar f11qa/benchmark/ppu_simd_probe.cpp)
    target_compile_definitions(fceux11_ppu_simd_probe_scalar PRIVATE SCALAR_PROBE)

    add_executable(fceux11_ppu_simd_probe_sse42 f11qa/benchmark/ppu_simd_probe.cpp)
    target_compile_options(fceux11_ppu_simd_probe_sse42 PRIVATE /arch:SSE2)

    add_executable(fceux11_ppu_simd_probe_avx2 f11qa/benchmark/ppu_simd_probe.cpp)
    target_compile_options(fceux11_ppu_simd_probe_avx2 PRIVATE /arch:AVX2)

    # F11QA P1 — Headless smoke test (null driver, no Qt linkage).
    fceux11_add_headless_test_executable(fceux11_headless_smoke_test
        f11qa/headless_smoke_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME headless_smoke_test
             COMMAND fceux11_headless_smoke_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})
    if(WIN32)
        set_tests_properties(headless_smoke_test PROPERTIES ENVIRONMENT_MODIFICATION
                "${_FCEUX11_TEST_PATH_MODIFICATIONS}")
    endif()

    # F11QA P2 — blargg $6000 test ROM runner (Hardware Consistency Check executor).
    # v1.17 Task1-C1: migrated to Rust (f11qa_blargg_runner target below);
    # C++ blargg_runner.cpp deleted after 177/177 parity verified (9488773).

    # F11QA P3 — Headless Lua script runner (null driver, no Qt).
    # v1.17 Task1 (lua): migrated to Rust (f11qa_lua_runner);
    # C++ lua_runner.cpp deleted after parity over the lua test scripts
    # was verified.
    fceux11_add_headless_test_executable(f11qa_lua_runner
        f11qa/lua_rust_main.cpp
        git_info_stub.cpp
    )
    target_include_directories(f11qa_lua_runner PRIVATE
        ${CMAKE_SOURCE_DIR}/tests/f11qa/core
    )
    target_link_libraries(f11qa_lua_runner PRIVATE
        userenv
        ws2_32
        dbghelp
    )
    target_compile_definitions(f11qa_lua_runner PRIVATE
        __HEADLESS_DRIVER__
    )
    add_test(NAME lua_bit_test_headless
             COMMAND f11qa_lua_runner
             lua_scripts/test_bit.lua
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})
    if(WIN32)
        set_tests_properties(lua_bit_test_headless PROPERTIES ENVIRONMENT_MODIFICATION
                "${_FCEUX11_TEST_PATH_MODIFICATIONS}")
    endif()

    # v2.0.4 r15 — regression lock for the lua runner's HONESTY.
    # A script that dies with a Lua error (or never completes) must make the
    # runner exit non-zero.  Before this lock the runner silently `break`ed on
    # a failed emulation step and reported "script completed (all assertions
    # passed)" -- which is exactly why the kgmqa-123 frameadvance gate was blind
    # to the whole yield/resume path (it was also invoked without a ROM, so the
    # emulation step failed on the very first iteration).
    # WILL_FAIL inverts ctest's exit-code check: the OLD behaviour (exit 0)
    # makes this case FAIL, the NEW behaviour (non-zero) makes it pass.
    add_test(NAME lua_runner_rejects_failed_script
             COMMAND f11qa_lua_runner
             ${CMAKE_SOURCE_DIR}/scripts/repro/lua_error_probe.lua
             --rom ${CMAKE_CURRENT_SOURCE_DIR}/fixtures/nestest.nes
             --frames 10
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})
    set_tests_properties(lua_runner_rejects_failed_script PROPERTIES WILL_FAIL TRUE TIMEOUT 60)
    if(WIN32)
        set_tests_properties(lua_runner_rejects_failed_script PROPERTIES ENVIRONMENT_MODIFICATION
                "${_FCEUX11_TEST_PATH_MODIFICATIONS}")
    endif()

    # v2.0.4 r15 — second regression lock, targeting the *other* half of the
    # same defect: a script that never completes (here: yields forever) and is
    # run WITHOUT a ROM.  The runner's emulation step then fails on the first
    # iteration.  The OLD runner broke out of its frame loop silently there and
    # exited 0 -- i.e. "all assertions passed" for a script that never ran a
    # single frame.  That is precisely the hole kgmqa-123 fell into, so this
    # case is the mutation leg: revert the runner change and it goes RED.
    add_test(NAME lua_runner_rejects_incomplete_script
             COMMAND f11qa_lua_runner
             ${CMAKE_SOURCE_DIR}/scripts/repro/lua_never_completes.lua
             --frames 60
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})
    set_tests_properties(lua_runner_rejects_incomplete_script PROPERTIES WILL_FAIL TRUE TIMEOUT 60)
    if(WIN32)
        set_tests_properties(lua_runner_rejects_incomplete_script PROPERTIES ENVIRONMENT_MODIFICATION
                "${_FCEUX11_TEST_PATH_MODIFICATIONS}")
    endif()

    # =========================================================================
    # F11QA P5 — In-process direct runner (Stage-2 §七 C-3 + C-5).
    #
    # Stage-2 collapses the original P5 implementation into the headless test
    # helper. The Rust side exports f11qa_direct_main via fceux11_rust.lib
    # (see C-1 in src/rust/src/lib.rs); no separate f11qa.lib is produced
    # and no second cargo invocation is needed.
    #
    # Produces: f11qa_direct_runner.exe
    # Links:    fceux11_drivers_null + fceux11_core + fceux11_utils
    #           + fceux11_rust.lib (carrying f11qa_direct_main)
    #           + userenv / ws2_32 / dbghelp (per `cargo rustc --print
    #           native-static-libs`; kernel32 auto-linked, ntdll via
    #           fceux11_add_headless_test_executable helper at line 65-67).
    # =========================================================================
    if(FCEUX11_ENABLE_RUST)
        fceux11_add_headless_test_executable(f11qa_direct_runner
            f11qa_direct_main.cpp
            git_info_stub.cpp
        )
        target_include_directories(f11qa_direct_runner PRIVATE
            ${CMAKE_SOURCE_DIR}/tests/f11qa/core
        )
        # Stage-2 §七 C-3: native-static-libs reported by cargo (kernel32
        # auto-linked, ntdll via fceux11_add_headless_test_executable helper;
        # userenv / ws2_32 / dbghelp must be explicit because MSVC's
        # link.exe does not auto-resolve them from rlib object imports).
        target_link_libraries(f11qa_direct_runner PRIVATE
            userenv
            ws2_32
            dbghelp
        )
        target_compile_definitions(f11qa_direct_runner PRIVATE
            __HEADLESS_DRIVER__
        )

        # P5: CTest entry for direct runner Hardware Consistency Check validation.
        # Compares direct mode output vs subprocess mode to verify parity.
        #
        # Stage-2 fix (f11qa_direct_smoke WORKING_DIRECTORY): the
        # manifest ROM paths are authored as 'fixtures/...' relative to
        # the tests/ directory, not to the project root. Setting
        # WORKING_DIRECTORY to tests/ makes those paths resolve correctly
        # without rewriting the manifest or having the runner prepend
        # 'tests/'.
        add_test(NAME f11qa_direct_smoke
                 COMMAND f11qa_direct_runner
                 --manifest tests.json
                 --output ${CMAKE_BINARY_DIR}/f11qa_direct_matrix.json
                 WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})
        # A-2 (2026-11-19): the artifact tests.json has 123 cases, all
        # subprocess-style (no input.rom entries), so the direct runner
        # executed 0 of 123 and still exited 0 -- ctest judged this entry
        # "Passed" while nothing ran (vacuous gate, v2.0.5 r13 ⑥). The
        # runner now refuses that state: runner::direct_mode_honesty_guard
        # (src/rust/crates/f11qa/src/runner/mod.rs) prints a fixed message
        # to stderr and the process exits non-zero. This entry is therefore
        # WILL_FAIL with FAIL_REGULAR_EXPRESSION matching the fixed
        # message fragment "executed 0 of":
        #   - guard present  => runner exits non-zero with the message
        #                      => ctest reports "Expected Fail" => gate green;
        #   - guard removed  => runner exits 0, no message
        #                      => ctest reports "Failed" (expected to fail
        #                         but passed) => gate red.
        # Mutation check (discipline 3): comment out the
        # direct_mode_honesty_guard call in direct_entry::kagami_qa_direct_main
        # (src/rust/crates/f11qa/src/lib.rs), rebuild, then
        # `ctest -R f11qa_direct_smoke` must report Failed; restore the
        # call and it must report "Expected Fail" again.
        # (Known WILL_FAIL limit: ctest cannot tell WHICH leg fired, so a
        # non-zero exit for an unrelated reason would also read "Expected
        # Fail" -- the regex narrows the honest path to the guard message.)
        set_tests_properties(f11qa_direct_smoke PROPERTIES
                WILL_FAIL TRUE
                FAIL_REGULAR_EXPRESSION "executed 0 of"
                TIMEOUT 120)
        if(WIN32)
            set_tests_properties(f11qa_direct_smoke PROPERTIES ENVIRONMENT_MODIFICATION
                    "${_FCEUX11_TEST_PATH_MODIFICATIONS}")
        endif()

        # =====================================================================
        # Task 1 / C-1 — Rust blargg batch harness (replaces blargg_runner.cpp).
        #
        # Kept alongside the C++ runner until parity over the 177-ROM
        # blargg_manifest.json is verified (Track C gate). Same link pattern
        # as f11qa_direct_runner: headless null driver + fceux11_rust.lib
        # carrying f11qa_blargg_main + userenv/ws2_32/dbghelp.
        # =====================================================================
        fceux11_add_headless_test_executable(f11qa_blargg_runner
            f11qa/blargg_rust_main.cpp
            git_info_stub.cpp
        )
        target_include_directories(f11qa_blargg_runner PRIVATE
            ${CMAKE_SOURCE_DIR}/tests/f11qa/core
        )
        target_link_libraries(f11qa_blargg_runner PRIVATE
            userenv
            ws2_32
            dbghelp
        )
        target_compile_definitions(f11qa_blargg_runner PRIVATE
            __HEADLESS_DRIVER__
        )
        # CTest entry: smoke run via the Rust harness (nestest 60 frames,
        # expected PASS). The full 177-ROM batch is exercised by the CI
        # matrix step (blargg_rust_smoke_full via f11qa.yml), not by
        # CTest, because the batch legitimately exits 1 when the 33 known
        # precision FAILs are present.
        add_test(NAME blargg_rust_smoke
                 COMMAND f11qa_blargg_runner
                 --rom fixtures/nestest.nes --frames 60
                 WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})
        if(WIN32)
            set_tests_properties(blargg_rust_smoke PROPERTIES ENVIRONMENT_MODIFICATION
                    "${_FCEUX11_TEST_PATH_MODIFICATIONS}")
        endif()

        # =====================================================================
        # Task 1 / C-2 — Rust ROM regression harness (replaces
        # rom_regression_test.cpp). Same link pattern as blargg_rust_runner.
        # =====================================================================
        fceux11_add_headless_test_executable(f11qa_rom_regression_runner
            f11qa/rom_regression_rust_main.cpp
            git_info_stub.cpp
        )
        target_include_directories(f11qa_rom_regression_runner PRIVATE
            ${CMAKE_SOURCE_DIR}/tests/f11qa/core
        )
        target_link_libraries(f11qa_rom_regression_runner PRIVATE
            userenv
            ws2_32
            dbghelp
        )
        target_compile_definitions(f11qa_rom_regression_runner PRIVATE
            __HEADLESS_DRIVER__
        )
        add_test(NAME rom_regression_rust_smoke
                 COMMAND f11qa_rom_regression_runner
                 WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})
        if(WIN32)
            set_tests_properties(rom_regression_rust_smoke PROPERTIES ENVIRONMENT_MODIFICATION
                    "${_FCEUX11_TEST_PATH_MODIFICATIONS}")
        endif()

        # =====================================================================
        # Task 1 / C-3 — Rust savestate regression harness (replaces
        # savestate_regression_test.cpp). Same link pattern.
        # =====================================================================
        fceux11_add_headless_test_executable(f11qa_savestate_regression_runner
            f11qa/savestate_regression_rust_main.cpp
            git_info_stub.cpp
        )
        target_include_directories(f11qa_savestate_regression_runner PRIVATE
            ${CMAKE_SOURCE_DIR}/tests/f11qa/core
        )
        target_link_libraries(f11qa_savestate_regression_runner PRIVATE
            userenv
            ws2_32
            dbghelp
        )
        target_compile_definitions(f11qa_savestate_regression_runner PRIVATE
            __HEADLESS_DRIVER__
        )
        add_test(NAME savestate_regression_rust_smoke
                 COMMAND f11qa_savestate_regression_runner
                 WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})
        if(WIN32)
            set_tests_properties(savestate_regression_rust_smoke PROPERTIES ENVIRONMENT_MODIFICATION
                    "${_FCEUX11_TEST_PATH_MODIFICATIONS}")
        endif()

        # =====================================================================
        # Task 1 (mapper) — Rust mapper byte-diff harness (replaces
        # core/mapper_byte_diff_test.cpp). Same link pattern.
        # =====================================================================
        fceux11_add_headless_test_executable(f11qa_mapper_byte_diff_runner
            f11qa/mapper_byte_diff_rust_main.cpp
            git_info_stub.cpp
        )
        target_include_directories(f11qa_mapper_byte_diff_runner PRIVATE
            ${CMAKE_SOURCE_DIR}/tests/f11qa/core
        )
        target_link_libraries(f11qa_mapper_byte_diff_runner PRIVATE
            userenv
            ws2_32
            dbghelp
        )
        target_compile_definitions(f11qa_mapper_byte_diff_runner PRIVATE
            __HEADLESS_DRIVER__
        )
        add_test(NAME mapper_byte_diff_rust_smoke
                 COMMAND f11qa_mapper_byte_diff_runner
                 WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})
        if(WIN32)
            set_tests_properties(mapper_byte_diff_rust_smoke PROPERTIES ENVIRONMENT_MODIFICATION
                    "${_FCEUX11_TEST_PATH_MODIFICATIONS}")
        endif()
    endif()

    # P3 batch 3 worker A anchor gate -- stable key origH01 (legacy boards
    # 34.cpp / 82.cpp / 99.cpp / lh32.cpp / 156.cpp / 177.cpp / 246.cpp /
    # ks7012.cpp; 8 scenarios).  The group test drives every legacy board in
    # its own child process and compares the aggregated steps against
    # tests/fixtures/golden_origH01_fingerprint.txt.  The probe header is a
    # listed dependency so a probe edit rebuilds the target.
    fceux11_add_test_executable(fceux11_mapper_b3a_anchor_test
        f11qa/boards/mapper_b3a_anchor_test.cpp
        f11qa/boards/mapper_b3a_anchor_probe.h
        git_info_stub.cpp
    )
    add_test(NAME mapper_b3a_anchor_test
             COMMAND fceux11_mapper_b3a_anchor_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # P3 batch 3 worker B anchor gate -- stable keys origH02 / origH03 /
    # origH04 / origH05 (current families F07 / F08 / F26 / F27).  The group
    # test drives every legacy board in its own child process and compares
    # the aggregated steps against tests/fixtures/
    # golden_origH02_fingerprint.txt, golden_origH03_fingerprint.txt,
    # golden_origH04_fingerprint.txt, golden_origH05_fingerprint.txt.  The
    # probe header is a listed dependency so a probe edit rebuilds the target.
    fceux11_add_test_executable(fceux11_mapper_b3b_anchor_test
        f11qa/boards/mapper_b3b_anchor_test.cpp
        f11qa/boards/mapper_b3b_anchor_probe.h
        git_info_stub.cpp
    )
    add_test(NAME mapper_b3b_anchor_test
             COMMAND fceux11_mapper_b3b_anchor_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # P3 batch-3 worker C anchor gate -- stable keys origH06 / origH07 /
    # origH08 / origH09 / origH10 (ks7037.cpp, pec-586.cpp, 190.cpp, 32.cpp,
    # 186.cpp).  The group test drives every legacy board in its own child
    # process and compares the aggregated steps against tests/fixtures/
    # golden_origH06_fingerprint.txt .. golden_origH10_fingerprint.txt.
    # The probe header is a listed dependency so a probe edit rebuilds the
    # target.
    fceux11_add_test_executable(fceux11_mapper_b3c_anchor_test
        f11qa/boards/mapper_b3c_anchor_test.cpp
        f11qa/boards/mapper_b3c_anchor_probe.h
        git_info_stub.cpp
    )
    add_test(NAME mapper_b3c_anchor_test
             COMMAND fceux11_mapper_b3c_anchor_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # P3 batch 3 worker D anchor gate -- stable keys origH11 / origH12.
    # origH11 = src/boards/68.cpp (iNES 68); origH12 = src/boards/sachen.cpp
    # (15 iNES faces: 133,136,137,138,139,141,143,145,146,147,148,149,150,
    # 160,243).  Each face runs in its own child process and the aggregated
    # steps are compared against tests/fixtures/golden_origH11_fingerprint.txt
    # and golden_origH12_fingerprint.txt.  The probe header is a listed
    # dependency so a probe edit rebuilds the target.
    fceux11_add_test_executable(fceux11_mapper_b3d_anchor_test
        f11qa/boards/mapper_b3d_anchor_test.cpp
        f11qa/boards/mapper_b3d_anchor_probe.h
        git_info_stub.cpp
    )
    add_test(NAME mapper_b3d_anchor_test
             COMMAND fceux11_mapper_b3d_anchor_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # P3 batch 3 worker A migration gate for origH01 (iNES 34 / 82 / 99 /
    # 125 (LH32) / 156 / 177 / 246 and UNIF KS7012, board code 630).  Leg 1
    # re-runs every scenario of mapper_b3a_anchor_probe.h in its own child
    # process and compares verbatim against the frozen legacy fixture
    # tests/fixtures/golden_origH01_fingerprint.txt (read-only, no capture);
    # leg 2 drives the direct Rust mapper C ABI (create / begin / power /
    # write / reset / resync / snapshot).  The probe header is a listed
    # dependency so a probe edit rebuilds the target.
    fceux11_add_test_executable(fceux11_mapper_p3e_migration_test
        f11qa/boards/mapper_p3e_migration_test.cpp
        f11qa/boards/mapper_b3a_anchor_probe.h
        git_info_stub.cpp
    )
    add_test(NAME mapper_p3e_migration_test
             COMMAND fceux11_mapper_p3e_migration_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # P3 batch 3 worker D migration gate for origH11 (68) and origH12 (the 15
    # sachen faces): the Rust state machines and bridge wiring through the
    # direct mapper C ABI (create / cells / begin / power / write / read /
    # reset / resync / snapshot).  The unchanged behavioural fingerprints live
    # in mapper_b3d_anchor_test.
    fceux11_add_test_executable(fceux11_mapper_p3h_migration_test
        f11qa/boards/mapper_p3h_migration_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME mapper_p3h_migration_test
             COMMAND fceux11_mapper_p3h_migration_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # P3 batch-3 worker C migration gate for origH06 (UNIF-only KS7037 /
    # LH10, 633 / 634), origH07 (iNES 257), origH08 (iNES 190), origH09
    # (iNES 32) and origH10 (iNES 186): the Rust state machines and bridge
    # wiring through the direct Rust mapper C ABI (create / cells / begin /
    # power / write / reset / resync / snapshot).  The unchanged behavioural
    # fingerprints live in mapper_b3c_anchor_test.
    fceux11_add_test_executable(fceux11_mapper_p3g_migration_test
        f11qa/boards/mapper_p3g_migration_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME mapper_p3g_migration_test
             COMMAND fceux11_mapper_p3g_migration_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # P3 batch 3 worker B migration gate -- direct Rust mapper C ABI leg for
    # origH02 (35/631), origH03 (15/632), origH04 (162/163/164) and origH05
    # (112): cells / begin / power / write / reset / resync / event /
    # snapshot.  The unchanged behavioural fingerprints live in
    # mapper_b3b_anchor_test.
    fceux11_add_test_executable(fceux11_mapper_p3f_migration_test
        f11qa/boards/mapper_p3f_migration_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME mapper_p3f_migration_test
             COMMAND fceux11_mapper_p3f_migration_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})

    # ---------------------------------------------------------------------
    # Security P0 regression locks (2027-01-01).  Every test discriminates its
    # fix (red before, green after); see
    # docs/plans/FCEUX11-安全修复P0-派活基线-2027-01-01.md.
    #   A = S-01 / S-13 / N-01 (IPS zero-length RLE + EOF + leak)
    #   B = S-02 / S-03 / N-02 (AVI nested LIST + getFileBaseName capacity)
    #   C = S-04 (savestate chunk-6 validation + unsigned cursor)
    #   D = S-05 (minizip member-name NUL termination)
    # ---------------------------------------------------------------------
    fceux11_add_test_executable(fceux11_security_p0_a_test
        f11qa/boards/security_p0_a_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME security_p0_a_test
             COMMAND fceux11_security_p0_a_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})
    set_tests_properties(security_p0_a_test PROPERTIES TIMEOUT 180)

    fceux11_add_test_executable(fceux11_security_p0_b_test
        f11qa/boards/security_p0_b_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME security_p0_b_test
             COMMAND fceux11_security_p0_b_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})
    set_tests_properties(security_p0_b_test PROPERTIES TIMEOUT 180)

    fceux11_add_test_executable(fceux11_security_p0_c_test
        f11qa/boards/security_p0_c_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME security_p0_c_test
             COMMAND fceux11_security_p0_c_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})
    set_tests_properties(security_p0_c_test PROPERTIES TIMEOUT 180)

    fceux11_add_test_executable(fceux11_security_p0_d_test
        f11qa/boards/security_p0_d_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME security_p0_d_test
             COMMAND fceux11_security_p0_d_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})
    set_tests_properties(security_p0_d_test PROPERTIES TIMEOUT 180)
    fceux11_add_test_executable(fceux11_security_p0_s31_test
        f11qa/boards/security_p0_s31_test.cpp
        git_info_stub.cpp
    )
    add_test(NAME security_p0_s31_test
             COMMAND fceux11_security_p0_s31_test
             WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR})
    set_tests_properties(security_p0_s31_test PROPERTIES TIMEOUT 180)

    # v2.0.8 r9 -- apply the vcpkg runtime PATH to EVERY test in this
    # directory instead of to a hand-maintained name list.
    #
    # Why: the list form silently excluded newly added tests. The
    # sram_flush_test (added by v2.0.8 batch 2 P1) was not in it, so on CI
    # the exe ran without the vcpkg bin dir on PATH. It imports SDL2.dll /
    # Qt6*.dll, and the Windows loader raises the "missing DLL" dialog when
    # it cannot resolve them -- on a runner with no interactive desktop that
    # dialog blocks forever, so ctest killed the test after its 1500 s
    # timeout with NO output at all (the process never reached main()).
    # Every other test passed only because it happened to be on the list.
    #
    # The TESTS directory property is populated by add_test(), so this must
    # stay after the last add_test() call in this file.
    if(WIN32 AND DEFINED _FCEUX11_TEST_PATH_MODIFICATIONS)
        get_property(_FCEUX11_ALL_TESTS
                     DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}" PROPERTY TESTS)
        if(_FCEUX11_ALL_TESTS)
            set_tests_properties(${_FCEUX11_ALL_TESTS}
                PROPERTIES ENVIRONMENT_MODIFICATION
                        "${_FCEUX11_TEST_PATH_MODIFICATIONS}")
        endif()
    endif()
endif()
