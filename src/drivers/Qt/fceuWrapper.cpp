/* FCE Ultra - NES/Famicom Emulator
 *
 * Copyright notice for this file:
 *  Copyright (C) 2020 mjbudd77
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
// fceuWrapper.cpp
//
#include <stdio.h>
#include "driver_callbacks.h"
#include "utils/safe_string.h"
#include <stdlib.h>
#include <stdint.h>
#include <limits.h>
#include <vector>

#include <SDL.h>
#include <vector>
#include "utils/unzip.h"

#include <QFileInfo>
#include <QStyleFactory>
#include "Qt/main.h"
#include "Qt/throttle.h"
#include "Qt/config.h"
#include "Qt/dface.h"
#include "Qt/fceuWrapper.h"
#include "Qt/sram_flush.h"
#include <chrono>
// v2.0.8 C2/C3 O1: the message-log sink (Qt-free) and the core API that
// exposes the base directory.
#include "Qt/log_sink.h"
#include "io_api.h"
#include "gba_load.h"
#include "mapper0_rust.h"   // v2.0.10 P2: set_mapper_backend
#include "Qt/input.h"
#include "input/input_manager.h"
#include "Qt/sdl.h"
// v2.0 S4: the GBA pad is built from the user's actual bindings, which live in
// `GamePad[0].bmap` -- declared here, not in `Qt/input.h`. Reading them is what
// makes a rebind carry over to the GBA instead of being frozen at compile time.
#include "Qt/sdl-joystick.h"
#include "Qt/sdl-video.h"
#include "common/nes_shm.h"
#include "Qt/AviRecord.h"
#include "Qt/HexEditor.h"
#include "Qt/CheatsConf.h"
#include "Qt/SymbolicDebug.h"
#include "Qt/CodeDataLogger.h"
#include "Qt/ConsoleDebugger.h"
#include "Qt/ConsoleWindow.h"
#include "Qt/ConsoleUtilities.h"
#include "Qt/TasEditor/TasEditorWindow.h"
#include "Qt/fceux_git_info.h"

#include "common/cheat.h"
#include "../../fceu.h"
// v2.0.8 C1 (P3): FCEU_FlushGameSave (the periodic SRAM flush entry).
// cart.h expands DECLFR/DECLFW, which fceu.h defines above -- so this
// include has to stay after it.
#include "../../cart.h"
#include "../../cheat.h"
#include "../../movie.h"
#include "../../state.h"
#include "../../profiler.h"
#include "../../version.h"

#ifdef _S9XLUA_H
#include "../../fceulua.h"
#endif

#include "common/os_utils.h"
#include "common/configSys.h"
#include "utils/timeStamp.h"
#include "../../oldmovie.h"
#include "../../types.h"

#ifdef CREATE_AVI
#endif

#ifdef _MSC_VER 
//not #if defined(_WIN32) || defined(_WIN64) because we have strncasecmp in mingw
#define strncasecmp _strnicmp
#define strcasecmp _stricmp
#endif
//*****************************************************************
// Extern declarations — defined in fceu_globals.cpp
//*****************************************************************
extern int  dendy;
extern int  eoptions;
extern int  isloaded;
extern int  pal_emulation;
extern int  gametype;
extern int  closeFinishedMovie;
extern int  KillFCEUXonFrame;

extern bool turbo;
extern bool pauseAfterPlayback;
extern bool suggestReadOnlyReplay;
extern bool showStatusIconOpt;
extern bool drawInputAidsEnable;
extern bool usePaletteForVideoBg;
extern unsigned int gui_draw_area_width;
extern unsigned int gui_draw_area_height;

extern Config *g_config;
extern bool g_noConsole;
extern unsigned int emulatorCycleCount;

#ifdef CREATE_AVI
extern int mutecapture;
#endif

#ifdef _WIN32
// v0.3.15.x PHASE-3: DirectStorage probe cache. Populated once at
// fceuWrapperInit() entry; state.cpp and any other savestate I/O
// code reads it without performing the probe again. The actual
// IDStorageFactory takeover is deferred to v0.4.x.
#include "platform/win11/DirectStorageProbe.h"
#endif

static int inited = 0;
static int noconfig=0;
static int frameskip=0;
static int periodic_saves = 0;
// hotfix3 A-5 (QT-CRASH-08): the lock-state counters were plain
// int/bool. On x86 (TSO) aligned 32-bit ++/-- happened to be
// atomic in practice, but the C++ memory model makes no such
// guarantee and ARM/AArch64 readers could observe a torn value or
// re-ordered load.  Promote to std::atomic with acquire/release
// ordering so lock acquisition/release is properly synchronised.
static std::atomic<int>  mutexLocks{0};
static std::atomic<int>  mutexPending{0};
static std::atomic<bool> emulatorHasMutex{false};

extern double g_fpsScale;

/**
 * Initialize all of the subsystem drivers: video, audio, and joystick.
 */
static int
DriverInitialize(FCEUGI *gi)
{
	// v0.3.13: register input backend plugins (XInput, SDL, optional WGI)
	// before any legacy joystick initialization path runs.
	fceu11::input::InputManager::instance().registerDefaultBackends();

	if (InitVideo(gi) < 0)
	{
		return 0;
	}
	inited|=4;

	if (InitSound())
	{
		inited|=1;
	}

	if (InitJoysticks())
	{
		inited|=2;
	}

	int fourscore=0;
	g_config->getOption("SDL.FourScore", &fourscore);
	eoptions &= ~EO_FOURSCORE;
	if (fourscore)
	{
		eoptions |= EO_FOURSCORE;
	}

	InitInputInterface();
	return 1;
}

/**
 * Shut down all of the subsystem drivers: video, audio, and joystick.
 */
static void
DriverKill()
{
	if (!noconfig)
		g_config->save();

	KillJoysticks();
	fceu11::input::InputManager::instance().shutdownAll();

	if(inited&4)
		KillVideo();
	if(inited&1)
		KillSound();
	inited=0;
}

int LoadGameFromLua( const char *path )
{
	//printf("Load From Lua: '%s'\n", path);
	fceuWrapperUnLock();

	consoleWindow->emulatorThread->signalRomLoad(path);

	fceuWrapperLock();
	return 0;
}

/**
 * Reloads last game
 */
int reloadLastGame(void)
{
	std::string lastRom;
	g_config->getOption(std::string("SDL.LastOpenFile"), &lastRom);
	return LoadGame(lastRom.c_str(), false);
}

/**
 * Loads a game, given a full path/filename.  The driver code must be
 * initialized after the game is loaded, because the emulator code
 * provides data necessary for the driver code(number of scanlines to
 * render, what virtual input devices to use, etc.).
 */
int LoadGame(const char *path, bool silent)
{
	std::string fullpath;
	int gg_enabled, autoLoadDebug, autoOpenDebugger, autoInputPreset;

	if (isloaded){
		CloseGame();
	}

	QFileInfo fi( path );

	// Resolve absolute path to file
	if ( fi.exists() )
	{
		//printf("FI: '%s'\n", fi.absoluteFilePath().toStdString().c_str() );
		//printf("FI: '%s'\n", fi.canonicalFilePath().toStdString().c_str() );
		fullpath = fi.canonicalFilePath().toStdString();
	}
	else
	{
		fullpath.assign( path );
	}

	//printf("Fullpath: %zi '%s'\n", sizeof(fullpath), fullpath );

	// For some reason, the core of the emulator clears the state of 
	// the game genie option selection. So check the config each time
	// and re-enable the core game genie state if needed.
	g_config->getOption ("SDL.GameGenie", &gg_enabled);

	FCEUI_SetGameGenie (gg_enabled);

	// Set RAM Init Method Prior to Loading New Game
	g_config->getOption ("SDL.RamInitMethod", &RAMInitOption);

	// Load the game
	if(!fceu11::LoadGame(fullpath.c_str(), 1, silent)) {
		return 0;
	}

	if ( consoleWindow )
	{
		consoleWindow->addRecentRom( fullpath.c_str() );
	}

	hexEditorLoadBookmarks();

	g_config->getOption( "SDL.AutoLoadDebugFiles", &autoLoadDebug );

	if ( autoLoadDebug )
	{
		loadGameDebugBreakpoints();
	}

	g_config->getOption( "SDL.AutoOpenDebugger", &autoOpenDebugger );

	if ( autoOpenDebugger && !debuggerWindowIsOpen() )
	{
		consoleWindow->openDebugWindow();
	}

	debugSymbolTable.loadGameSymbols();

	updateCheatDialog();

	CDLoggerROMChanged();

	int state_to_load;
	g_config->getOption("SDL.AutoLoadState", &state_to_load);
	if (state_to_load >= 0 && state_to_load < 10){
	    fceu11::SelectStateSlot(state_to_load, 0);
	    fceu11::LoadStateFile(NULL, false);
	}

	g_config->getOption( "SDL.AutoInputPreset", &autoInputPreset );

	if ( autoInputPreset )
	{
		loadInputSettingsFromFile();
	}

	ParseGIInput(GameInfo);
	RefreshThrottleFPS();

	if(!DriverInitialize(GameInfo)) {
		return(0);
	}
	
	// set pal/ntsc
	int id, region, autoDetectPAL;
	g_config->getOption("SDL.PAL", &region);
	g_config->getOption("SDL.AutoDetectPAL", &autoDetectPAL);

	if ( autoDetectPAL )
	{
		id = fceu11::GetCurrentVidSystem(NULL, NULL);

		if ( region == 2 )
		{	// Dendy mode:
			//   Run PAL Games as PAL
			//   Run NTSC Games as Dendy
			if ( id == 1 )
			{
				g_config->setOption("SDL.PAL", id);
				fceu11::SetRegion(id);
			}
			else
			{
				fceu11::SetRegion(region);
			}
		}
		else
		{	// Run NTSC games as NTSC and PAL games as PAL
			g_config->setOption("SDL.PAL", id);
			fceu11::SetRegion(id);
		}
	}
	else
	{
		// If not Auto-detection of region,
		// Strictly enforce region GUI selection
		// Does not matter what type of game is 
		// loaded, the current region selection is used 
		fceu11::SetRegion(region);
	}

	// Always re-calculate video dimensions after setting region.
	CalcVideoDimensions();

	// Force re-send of video settings to console viewer
	if ( consoleWindow )
	{
		consoleWindow->videoReset();
	}

	g_config->getOption("SDL.SwapDuty", &id);
	swapDuty = id;
	
	// Wave Recording done through menu or hotkeys
	//std::string filename;
	//g_config->getOption("SDL.Sound.RecordFile", &filename);
	//if (filename.size()) 
	//{
	//	if (!fceu11::BeginWaveRecord(filename.c_str())) {
	//		g_config->setOption("SDL.Sound.RecordFile", "");
	//	}
	//}
	isloaded = 1;

	// hotfix4 D-8: NetPlay removed; FCEUD_NetworkConnect no longer reachable.
	return 1;
}

/**
 * Closes a game.  Frees memory, and deinitializes the drivers.
 */
int
CloseGame(void)
{
	std::string filename;

	if ( nes_shm )
	{	// Clear Screen on Game Close
		nes_shm->clear_pixbuf();
		nes_shm->blitUpdated.store(1, std::memory_order_release);
	}

	if (!isloaded) {
		return(0);
	}

	// If the emulation thread is stuck hanging at a breakpoint,
	// disable breakpoint debugging and wait for the thread to 
	// complete its frame. So that it is idle with a minimal call
	// stack when we close the ROM. After thread has completed the
	// frame, it is then safe to re-enable breakpoint debugging.
	if ( debuggerWaitingAtBreakpoint() )
	{
		bpDebugSetEnable(false);

		if ( fceuWrapperIsLocked() )
		{
			fceuWrapperUnLock();
			msleep(100);
			fceuWrapperLock();
		}
		else
		{
			msleep(100);
		}
		bpDebugSetEnable(true);
	}

	hexEditorSaveBookmarks();
	saveGameDebugBreakpoints();
	debuggerClearAllBreakpoints();
	debuggerClearAllBookmarks();

	debugSymbolTable.save();
	debugSymbolTable.clear();
	CDLoggerROMClosed();

	int state_to_save;
	g_config->getOption("SDL.AutoSaveState", &state_to_save);
	if (state_to_save < 10 && state_to_save >= 0){
	    fceu11::SelectStateSlot(state_to_save, 0);
	    fceu11::SaveStateFile(NULL, false);
	}

	int autoInputPreset;
	g_config->getOption( "SDL.AutoInputPreset", &autoInputPreset );

	if ( autoInputPreset )
	{
		saveInputSettingsToFile();
	}

	if ( tasWin != NULL )
	{
		tasWin->requestWindowClose();
	}

	// v2.0.1 S4 -- a GBA session is torn down by its own module, and the NES
	// teardown is skipped for it.
	//
	// `fceu11::CloseGame()` is actively harmful to a GBA session, in two
	// independent ways:
	//
	//  1. It calls `GameInterface(GI_CLOSE)`. `GameInterface` is assigned in
	//     exactly one place -- inside `FCEUXLoad`, which only the iNES/NSF/
	//     UNIF/FDS loaders reach, and only when one of them claims the file.
	//     `GbaLoad` never assigns it. In a process that has only ever opened a
	//     `.gba` it is still the null pointer it was zero-initialised to, so
	//     that line is a call through null. (After a NES game has been opened
	//     it is worse than null: it still points at `FCEUXGameInterface`, so
	//     the NES close runs against a machine that is not an NES.)
	//  2. It writes a "-resume" NES savestate when `AutoResumePlay` is on,
	//     from a machine that has no NES state to save, into the slot the user
	//     keeps their real states in.
	//
	// The guard is `fceu11_gba_active()`, which is false for every NES session,
	// so the NES branch below is reached byte-for-byte unchanged. That is the
	// whole reason this lives in the Qt layer rather than inside
	// `FCEU_CloseGame()`: the core file stays exactly as it was.
	//
	// The `GameInfo` free is here rather than left to the core because
	// `LoadGameVirtual` allocates one *before* it runs the loader chain
	// (`fceu.cpp`), so a GBA session does own one even though `GbaLoad` never
	// populates it. Skipping the NES teardown would otherwise leak it on every
	// open/close cycle.
	if ( fceu11_gba_active() )
	{
		fceu11_gba_deactivate();
		delete GameInfo;
		GameInfo = 0;
	}
	else
	{
		fceu11::CloseGame();
	}

	DriverKill();
	isloaded = 0;
	GameInfo = 0;

	g_config->getOption("SDL.Sound.RecordFile", &filename);
	if(filename.size()) {
		fceu11::EndWaveRecord();
	}

	InputUserActiveFix();
	return(1);
}

int  fceuWrapperSoftReset(void)
{
	if ( isloaded )
	{
		ResetNES();
	}
	return 0;
}

int  fceuWrapperHardReset(void)
{
	if ( isloaded && GameInfo )
	{
		char romPath[2048];

		romPath[0] = 0;

		if ( !GameInfo->archiveFilename.empty() )
		{
			FCEU_strlcpy(romPath, sizeof(romPath), GameInfo->archiveFilename.c_str());
		}
		else if ( !GameInfo->filename.empty() )
		{
			FCEU_strlcpy(romPath, sizeof(romPath), GameInfo->filename.c_str());
		}

		if ( romPath[0] != 0 )
		{
			CloseGame();
			//printf("Loading: '%s'\n", romPath );
			LoadGame ( romPath );
		}
	}
	return 0;
}

int  fceuWrapperTogglePause(void)
{
	if ( isloaded )
	{
		fceu11::ToggleEmulationPause();
	}
	return 0;
}

bool fceuWrapperGameLoaded(void)
{
	return (isloaded ? true : false);
}

void fceuWrapperRequestAppExit(void)
{
	if ( consoleWindow )
	{
		consoleWindow->requestClose();
	}
}

static const char *DriverUsage =
"Option         Value   Description\n"
"--pal          {0|1}   Use PAL timing.\n"
"--newppu       {0|1}   Enable the new PPU core. (WARNING: May break savestates)\n"
"--input(1,2)   d       Set which input device to emulate for input 1 or 2.\n"
"                         Devices:  gamepad zapper powerpad.0 powerpad.1\n"
"                         arkanoid\n"
"--input(3,4)   d       Set the famicom expansion device to emulate for\n"
"                       input(3, 4)\n"
"                          Devices: quizking hypershot mahjong toprider ftrainer\n"
"                          familykeyboard oekakids arkanoid shadow bworld\n"
"                          4player\n"
"--gamegenie    {0|1}   Enable emulated Game Genie.\n"
"--frameskip    x       Set # of frames to skip per emulated frame.\n"
"--xres         x       Set horizontal resolution for full screen mode.\n"
"--yres         x       Set vertical resolution for full screen mode.\n"
"--autoscale    {0|1}   Enable autoscaling in fullscreen. \n"
"--keepratio    {0|1}   Keep native NES aspect ratio when autoscaling. \n"
"--(x/y)scale   x       Multiply width/height by x. \n"
"                         (Real numbers >0 with OpenGL, otherwise integers >0).\n"
"--(x/y)stretch {0|1}   Stretch to fill surface on x/y axis (OpenGL only).\n"
"--fullscreen   {0|1}   Enable full screen mode.\n"
"--noframe      {0|1}   Hide title bar and window decorations.\n"
"--special      {1-4}   Use special video scaling filters\n"
"                         (1 = hq2x; 2 = Scale2x; 3 = NTSC 2x; 4 = hq3x;\n"
"                         5 = Scale3x; 6 = Prescale2x; 7 = Prescale3x; 8=Precale4x; 9=PAL)\n"
"--palette      f       Load custom global palette from file f.\n"
"--sound        {0|1}   Enable sound.\n"
"--soundrate    x       Set sound playback rate to x Hz.\n"
"--soundq      {0|1|2}  Set sound quality. (0 = Low 1 = High 2 = Very High)\n"
"--soundbufsize x       Set sound buffer size to x ms.\n"
"--volume      {0-256}  Set volume to x.\n"
"--soundrecord  f       Record sound to file f.\n"
"--playmov      f       Play back a recorded FCM/FM2/FM3 movie from filename f.\n"
"--pauseframe   x       Pause movie playback at frame x.\n"
"--fcmconvert   f       Convert fcm movie file f to fm2.\n"
"--ripsubs      f       Convert movie's subtitles to srt\n"
"--subtitles    {0|1}   Enable subtitle display\n"
"--fourscore    {0|1}   Enable fourscore emulation\n"
"--no-config    {0|1}   Use default config file and do not save\n"
"--net          s       Connect to server 's' for TCP/IP network play.\n"
"--port         x       Use TCP/IP port x for network play.\n"
"--user         x       Set the nickname to use in network play.\n"
"--pass         x       Set password to use for connecting to the server.\n"
"--netkey       s       Use string 's' to create a unique session for the\n"
"                       game loaded.\n"
"--players      x       Set the number of local players in a network play\n"
"                       session.\n"
"--rp2mic       {0|1}   Replace Port 2 Start with microphone (Famicom).\n"
"--4buttonexit {0|1}    exit the emulator when A+B+Select+Start is pressed\n"
"--loadstate {0-9|>9}   load from the given state when the game is loaded\n"
"--savestate {0-9|>9}   save to the given state when the game is closed\n"
"                         to not save/load automatically provide a number\n"
"                         greater than 9\n"
"--periodicsaves {0|1}  enable automatic periodic saving.  This will save to\n"
"                         the state passed to --savestate\n";

static void ShowUsage(const char *prog)
{
	int i,j;
	FCEUD_Message("Starting " FCEU_NAME_AND_VERSION "...\n");
	printf("\nUsage is as follows:\n%s <options> filename\n\n",prog);
	puts(DriverUsage);
#ifdef _S9XLUA_H
	puts ("--loadlua      f       Loads lua script from filename f.");
#endif
#ifdef CREATE_AVI
	puts ("--mute        {0|1}    Mutes FCEUX while still passing the audio stream to\n                         mencoder during avi creation.");
#endif
	puts ("--style=KEY            Use Qt GUI Style based on supplied key. Available system style keys are:\n");
	puts ("--no-console           Skip AttachConsole + freopen redirection. Useful when launched from a\n");
	puts ("                       pseudo-tty parent (MSYS2 mintty, WSL) to avoid the v0.3.14 BUG C\n");
	puts ("                       crash, or when double-clicked from Explorer and you do not want\n");
	puts ("                       the existing console window to receive stdout/stderr.\n");

	QStringList styleList = QStyleFactory::keys();

	j=0;
	for (i=0; i<styleList.size(); i++)
	{
		printf("  %16s  ", styleList[i].toStdString().c_str() ); j++;

		if ( j >= 4 )
		{
			printf("\n"); j=0;
		}
	}
	printf("\n\n");
	printf(" Custom Qt stylesheets (.qss files) may be used by setting an\n");
	printf(" environment variable named FCEUX_QT_STYLESHEET equal to the \n");
	printf(" full (absolute) path to the qss file.\n");

	puts("");
	printf("Compiled with SDL version %d.%d.%d\n", SDL_MAJOR_VERSION, SDL_MINOR_VERSION, SDL_PATCHLEVEL );
	SDL_version v; 
	SDL_GetVersion(&v);
	printf("Linked with SDL version %d.%d.%d\n", v.major, v.minor, v.patch);
  	printf("Compiled with QT version %d.%d.%d\n", QT_VERSION_MAJOR, QT_VERSION_MINOR, QT_VERSION_PATCH );
	printf("git URL: %s\n", fceu_get_git_url() );
	printf("git Rev: %s\n", fceu_get_git_rev() );
	
}

// BUG-V205-02: Config::_parseArgs() rejects any long argument it does not
// know with a plain `return -1`, which silently dropped the ROM argument
// following a driver-consumed flag (`--no-console rom.nes` loaded nothing,
// no error).  Flags handed to this function are skipped by _parseArgs()
// instead.  The registry lives in configSys.cpp as a file-scope static --
// deliberately NOT a Config member, so the Config class layout stays
// untouched (the first fix attempt in the v2.0.5 line added a member, the
// exe died before argument parsing, and the attempt was reverted).
extern void fceux11_config_register_pass_through_flag(const char *flag);

// Pre-GUI initialization.
int  fceuWrapperPreInit( int argc, char *argv[] )
{
	for (int i=0; i<argc; i++)
	{
		if ( (strcmp(argv[i], "--help") == 0) || (strcmp(argv[i],"-h") == 0) )
		{
			ShowUsage(argv[0]);
			exit(0);
		}
		else if ( strcmp(argv[i], "--no-gui") == 0)
		{
			printf("Error: Qt/SDL version does not support --no-gui option.\n");
			exit(1);
		}
		else if ( strcmp(argv[i], "--version") == 0)
		{
			printf("%i.%i.%i\n", FCEU_VERSION_MAJOR, FCEU_VERSION_MINOR, FCEU_VERSION_PATCH);
			exit(0);
		}
		// v0.3.15.x PHASE-3: --no-console skips the AttachConsole +
		// freopen redirection in main.cpp. Useful when the launcher is
		// double-clicked from Explorer on a non-pseudo-tty parent (e.g.
		// cmd.exe) so the existing console window is not hijacked.
		//
		// BUG-V205-02: this flag is consumed here and by nobody else, so it
		// must also be registered as a pass-through flag for
		// Config::_parseArgs -- otherwise parse() hits it as an unknown
		// argument, returns -1, and the ROM argument after it is silently
		// ignored.
		else if ( strcmp(argv[i], "--no-console") == 0)
		{
			g_noConsole = true;
			fceux11_config_register_pass_through_flag("--no-console");
		}
	}
	return 0;
}

int  fceuWrapperInit( int argc, char *argv[] )
{
	int opt, error;
	std::string s;

	fceuWrapper_registerCallbacks();

	FCEUD_Message("Starting " FCEU_NAME_AND_VERSION "...\n");

	extern void fceux11_lua_SetMouseDataCallback(void (*fn)(uint32_t *md));
	extern void GetMouseData(uint32_t (&md)[3]);
	fceux11_lua_SetMouseDataCallback([](uint32_t *md) {
		uint32_t d[3];
		GetMouseData(d);
		md[0] = d[0]; md[1] = d[1]; md[2] = d[2];
	});

	/* SDL_INIT_VIDEO Needed for (joystick config) event processing? */
	if (SDL_Init(SDL_INIT_VIDEO)) 
	{
		printf("Could not initialize SDL: %s.\n", SDL_GetError());
		exit(-1);
	}
	if ( SDL_SetHint( SDL_HINT_JOYSTICK_ALLOW_BACKGROUND_EVENTS, "1" ) == SDL_FALSE )
	{
		printf("Error setting SDL_HINT_JOYSTICK_ALLOW_BACKGROUND_EVENTS\n");
	}

#ifdef _WIN32
	// v0.3.15.x PHASE-3: populate the cached DirectStorage probe
	// result once at startup so state.cpp's FCEUSS_Save() can read
	// g_directStorageCaps without paying the probe cost on every
	// savestate write. The result is logged at INFO level so the
	// build verification report can record the host capability.
	{
		const auto caps = fceu11::platform::win11::probeDirectStorage();
		fceu11::platform::win11::g_directStorageCaps = caps;
		if (caps.isSupported) {
			FCEUD_Message("DirectStorage 1.2 NVMe probe: SUPPORTED");
		} else {
			std::string msg = "DirectStorage 1.2 NVMe probe: unsupported (";
			msg += caps.errorReason;
			msg += ")";
			FCEUD_Message(msg.c_str());
		}
	}
#endif

	// Initialize the configuration system
	g_config = InitConfig();

	if ( !g_config )
	{
		printf("Error: Could not initialize configuration system\n");
		exit(-1);
	}

	// v2.0.8 C2/C3 O1: the base directory only exists from here on, so this
	// is where the message-log sink gets pointed at <base>/logs/. Anything
	// logged before this point was kept in memory and is flushed into the
	// file now.
	fceux11::LogSink::instance().open_for_base(fceu11::GetBaseDirectory());

	// The file sink can be switched off (the log view keeps working either
	// way -- it reads the in-memory ring, not the file).
	{
		int logToFile = 1;
		g_config->getOption("SDL.LogToFile", &logToFile);
		fceux11::LogSink::instance().set_enabled(logToFile != 0);
	}

	// v2.0.10 mapper0→Rust P2: hand the configured mapper backend to the core
	// before anything can load a ROM. The core still lets
	// FCEUX11_MAPPER_BACKEND override this, so a headless test can force a
	// backend without touching the config.
	{
		int mapperBackend = 0;
		g_config->getOption("SDL.MapperBackend", &mapperBackend);
		fceu11::set_mapper_backend(mapperBackend);
	}

	// initialize the infrastructure
	error = fceu11::Initialize();

	// v2.0.5 (PERF-02): initialise the frame pacing here, and not only on a
	// ROM change.  Until a ROM is loaded the throttle's frame-time constants
	// were still zero (RefreshThrottleFPS() only ran on a ROM change), so
	// SpeedThrottle() had no frame time to wait for.
	RefreshThrottleFPS();

	if (error != 1) 
	{
		printf("Error: Initializing FCEUI\n");
		ShowUsage(argv[0]);
		//SDL_Quit();
		exit(-1);
	}

	int romIndex = g_config->parse(argc, argv);

	// This is here so that a default fceux.cfg will be created on first
	// run, even without a valid ROM to play.
	// Unless, of course, there's actually --no-config given
	// mbg 8/23/2008 - this is also here so that the inputcfg routines can have 
    // a chance to dump the new inputcfg to the fceux.cfg  in case you didnt 
    // specify a rom  filename
	g_config->getOption("SDL.NoConfig", &noconfig);

	if (!noconfig)
	{
		g_config->save();
	}

	// update the input devices
	UpdateInput(g_config);

	// check for a .fcm file to convert to .fm2
	g_config->getOption ("SDL.FCMConvert", &s);
	g_config->setOption ("SDL.FCMConvert", "");
	if (!s.empty())
	{
		int okcount = 0;
		std::string infname = s.c_str();
		// produce output filename
		std::string outname;
		size_t dot = infname.find_last_of (".");
		if (dot == std::string::npos)
			outname = infname + ".fm2";
		else
			outname = infname.substr(0,dot) + ".fm2";
	  
		MovieData md;
		EFCM_CONVERTRESULT result = convert_fcm (md, infname);

		if (result == FCM_CONVERTRESULT_SUCCESS) {
			okcount++;
        // *outf = new EMUFILE;
		EMUFILE_FILE* outf = FCEUD_UTF8_fstream (outname, "wb");
		md.dump (outf,false);
		delete outf;
		FCEUD_Message ("Your file has been converted to FM2.\n");
	}
	else {
		FCEUD_Message ("Something went wrong while converting your file...\n");
	}
	  
		DriverKill();
	  WaitSoundProbeIdle(); // v2.0.5 (A1): no SDL_OpenAudio() may outlive SDL_Quit()
	  SDL_Quit();
	  return 0;
	}
	// If x/y res set to 0, store current display res in SDL.LastX/YRes
	int yres, xres;
	g_config->getOption("SDL.XResolution", &xres);
	g_config->getOption("SDL.YResolution", &yres);
	
	int autoResume;
	g_config->getOption("SDL.AutoResume", &autoResume);
	if(autoResume)
	{
		AutoResumePlay = true;
	}
	else
	{
		AutoResumePlay = false;
	}

	// Cheats
	g_config->getOption ("SDL.CheatsDisabled"     , &globalCheatDisabled);
	g_config->getOption ("SDL.CheatsDisableAutoLS", &disableAutoLSCheats);

	g_config->getOption ("SDL.DrawInputAids", &drawInputAidsEnable);

	// Initialize Autofire Pattern
	int autofireOnFrames=1, autofireOffFrames=1;
	g_config->getOption ("SDL.AutofireOnFrames" , &autofireOnFrames );
	g_config->getOption ("SDL.AutofireOffFrames", &autofireOffFrames);

	SetAutoFirePattern( autofireOnFrames, autofireOffFrames );

	// check to see if recording HUD to AVI is enabled
	int rh;
	g_config->getOption("SDL.RecordHUD", &rh);
	if( rh )
		fceu11::SetAviEnableHUDrecording(true);
	else
		fceu11::SetAviEnableHUDrecording(false);

	g_config->getOption("SDL.SuggestReadOnlyReplay"  , &suggestReadOnlyReplay);
	g_config->getOption("SDL.PauseAfterMoviePlayback", &pauseAfterPlayback);
	g_config->getOption("SDL.CloseFinishedMovie"     , &closeFinishedMovie);
	g_config->getOption("SDL.MovieBindSavestate"     , &bindSavestate);
	g_config->getOption("SDL.SubtitlesOnAVI"         , &subtitlesOnAVI);
	g_config->getOption("SDL.AutoMovieBackup"        , &autoMovieBackup);
	g_config->getOption("SDL.MovieFullSaveStateLoads", &fullSaveStateLoads);

	// check to see if movie messages are disabled
	int mm;
	g_config->getOption("SDL.MovieMsg", &mm);
	if( mm == 0)
		fceu11::SetAviDisableMovieMessages(true);
	else
		fceu11::SetAviDisableMovieMessages(false);
  
	g_config->getOption("SDL.AviVideoFormat", &opt);
	aviSetSelVideoFormat(opt);

	// check for a .fm2 file to rip the subtitles
	g_config->getOption("SDL.RipSubs", &s);
	g_config->setOption("SDL.RipSubs", "");
	if (!s.empty())
	{
		MovieData md;
		std::string infname;
		infname = s.c_str();
		FCEUFILE *fp = FCEU_fopen(s.c_str(), 0, "rb", 0);
		
		// load the movie and and subtitles
		extern bool LoadFM2(MovieData&, EMUFILE*, int, bool);
		LoadFM2(md, fp->stream, INT_MAX, false);
		LoadSubtitles(md); // fill subtitleFrames and subtitleMessages
		delete fp;
		
		// produce .srt file's name and open it for writing
		std::string outname;
		size_t dot = infname.find_last_of (".");
		if (dot == std::string::npos)
			outname = infname + ".srt";
		else
			outname = infname.substr(0,dot) + ".srt";
		FILE *srtfile;
		srtfile = fopen(outname.c_str(), "w");
		
		if (srtfile != NULL)
		{
			extern std::vector<int> subtitleFrames;
			extern std::vector<std::string> subtitleMessages;
			float fps = (md.palFlag == 0 ? 60.0988 : 50.0069); // NTSC vs PAL
			float subduration = 3; // seconds for the subtitles to be displayed
			for (size_t i = 0; i < subtitleFrames.size(); i++)
			{
				fprintf(srtfile, "%zi\n", i+1); // starts with 1, not 0
				double seconds, ms, endseconds, endms;
				seconds = subtitleFrames[i]/fps;
				if (i+1 < subtitleFrames.size()) // there's another subtitle coming after this one
				{
					if (subtitleFrames[i+1]-subtitleFrames[i] < subduration*fps) // avoid two subtitles at the same time
					{
						endseconds = (subtitleFrames[i+1]-1)/fps; // frame x: subtitle1; frame x+1 subtitle2
					} else {
						endseconds = seconds+subduration;
							}
				} else {
					endseconds = seconds+subduration;
				}
				ms = modf(seconds, &seconds);
				endms = modf(endseconds, &endseconds);
				// this is just beyond ugly, don't show it to your kids
				fprintf(srtfile,
				"%02.0f:%02d:%02d,%03d --> %02.0f:%02d:%02d,%03d\n", // hh:mm:ss,ms --> hh:mm:ss,ms
				floor(seconds/3600),	(int)floor(seconds/60   ) % 60, (int)floor(seconds)	% 60, (int)(ms*1000),
				floor(endseconds/3600), (int)floor(endseconds/60) % 60, (int)floor(endseconds) % 60, (int)(endms*1000));
				fprintf(srtfile, "%s\n\n", subtitleMessages[i].c_str()); // new line for every subtitle
			}
		fclose(srtfile);
		printf("%d subtitles have been ripped.\n", (int)subtitleFrames.size());
		} else {
		FCEUD_Message("Couldn't create output srt file...\n");
		}
	  
		DriverKill();
		WaitSoundProbeIdle(); // v2.0.5 (A1): see fceuWrapperClose
		SDL_Quit();
		return 0;
	}

	nes_shm = open_nes_shm();

	if ( nes_shm == NULL )
	{
		printf("Error: Failed to open NES Shared memory\n");
		return -1;
	}

	// update the emu core
	UpdateEMUCore(g_config);

	CalcVideoDimensions();

	#ifdef CREATE_AVI
	g_config->getOption("SDL.VideoLog", &s);
	g_config->setOption("SDL.VideoLog", "");
	if(!s.empty())
	{
		NESVideoSetVideoCmd(s.c_str());
		LoggingEnabled = 1;
		g_config->getOption("SDL.MuteCapture", &mutecapture);
	} else {
		mutecapture = 0;
	}
	#endif

	{
		int id;
		g_config->getOption("SDL.InputDisplay", &id);
		extern int input_display;
		input_display = id;
		// not exactly an id as an true/false switch; still better than creating another int for that
		g_config->getOption("SDL.SubtitleDisplay", &id); 
		movieSubtitles = id ? true : false;
	}

	// Emulation Timing Mechanism
	{
		int timingMode;

		g_config->getOption("SDL.EmuTimingMech", &timingMode);

		setTimingMode( timingMode );
	}
	
	// load the hotkeys from the config life
	setHotKeys();

	// Initialize the State Recorder
	{
		bool srEnable = false;
		bool srUseTimeMode = false;
		int srHistDurMin = 15;
		int srFramesBtwSnaps = 60;
		int srTimeBtwSnapsMin = 0;
		int srTimeBtwSnapsSec = 3;
		int srCompressionLevel = 0;
		int pauseOnLoadTime = 3;
		int pauseOnLoad = StateRecorderConfigData::TEMPORARY_PAUSE;

		g_config->getOption("SDL.StateRecorderEnable", &srEnable);
		g_config->getOption("SDL.StateRecorderTimingMode", &srUseTimeMode);
		g_config->getOption("SDL.StateRecorderHistoryDurationMin", &srHistDurMin);
		g_config->getOption("SDL.StateRecorderFramesBetweenSnaps", &srFramesBtwSnaps);
		g_config->getOption("SDL.StateRecorderTimeBetweenSnapsMin", &srTimeBtwSnapsMin);
		g_config->getOption("SDL.StateRecorderTimeBetweenSnapsSec", &srTimeBtwSnapsSec);
		g_config->getOption("SDL.StateRecorderCompressionLevel", &srCompressionLevel);
		g_config->getOption("SDL.StateRecorderPauseOnLoad", &pauseOnLoad);
		g_config->getOption("SDL.StateRecorderPauseDuration", &pauseOnLoadTime);

		StateRecorderConfigData srConfig;

		srConfig.historyDurationMinutes = srHistDurMin;
		srConfig.timingMode = srUseTimeMode ?
					StateRecorderConfigData::TIME : StateRecorderConfigData::FRAMES;
		srConfig.timeBetweenSnapsMinutes = static_cast<float>( srTimeBtwSnapsMin ) +
			                          ( static_cast<float>( srTimeBtwSnapsSec ) / 60.0f );
		srConfig.framesBetweenSnaps = srFramesBtwSnaps;
		srConfig.compressionLevel = srCompressionLevel;
		srConfig.loadPauseTimeSeconds = pauseOnLoadTime;
		srConfig.pauseOnLoad = static_cast<StateRecorderConfigData::PauseType>(pauseOnLoad);

		FCEU_StateRecorderSetEnabled( srEnable );
		FCEU_StateRecorderSetConfigData( srConfig );
	}

	// Rom Load
	if (romIndex >= 0)
	{
		QFileInfo fi( argv[romIndex] );

		// Resolve absolute path to file
		if ( fi.exists() )
		{
			std::string fullpath = fi.canonicalFilePath().toStdString().c_str();

			error = LoadGame( fullpath.c_str() );

			if (error != 1)
			{
				DriverKill();
				WaitSoundProbeIdle(); // v2.0.5 (A1): see fceuWrapperClose
				SDL_Quit();
				return -1;
			}
			g_config->setOption("SDL.LastOpenFile", fullpath.c_str() );
			g_config->save();
		}
		else
		{
			// File was not found
			return -1;
		}
	}

	aviRecordInit();

	// movie playback
	g_config->getOption("SDL.Movie", &s);
	g_config->setOption("SDL.Movie", "");
	if (s != "")
	{
		if(s.find(".fm2") != std::string::npos || s.find(".fm3") != std::string::npos)
		{
			static int pauseframe;
			char replayReadOnlySetting;
			g_config->getOption("SDL.PauseFrame", &pauseframe);
			g_config->setOption("SDL.PauseFrame", 0);

			if (suggestReadOnlyReplay)
			{
				replayReadOnlySetting = true;
			}
			else
			{
				replayReadOnlySetting = fceu11::GetMovieToggleReadOnly();
			}
			FCEU_printf("Playing back movie located at %s\n", s.c_str());
			fceu11::LoadMovie(s.c_str(), replayReadOnlySetting, pauseframe ? pauseframe : false);
		}
		else
		{
		  FCEU_printf("Sorry, I don't know how to play back %s\n", s.c_str());
		}
		g_config->getOption("SDL.MovieLength",&KillFCEUXonFrame);
		printf("KillFCEUXonFrame %d\n",KillFCEUXonFrame);
	}
	
    int save_state;
    g_config->getOption("SDL.PeriodicSaves", &periodic_saves);
    g_config->getOption("SDL.AutoSaveState", &save_state);
    if(periodic_saves && save_state < 10 && save_state >= 0){
        fceu11::SelectStateSlot(save_state, 0);
    } else {
        periodic_saves = 0;
    }
	
#ifdef _S9XLUA_H
	// load lua script if option passed
	g_config->getOption("SDL.LuaScript", &s);
	g_config->setOption("SDL.LuaScript", "");
	if (s.size() > 0)
	{
		QFileInfo fi( s.c_str() );

		// Resolve absolute path to file
		if ( fi.exists() )
		{
			//printf("FI: '%s'\n", fi.absoluteFilePath().toStdString().c_str() );
			//printf("FI: '%s'\n", fi.canonicalFilePath().toStdString().c_str() );
			s = fi.canonicalFilePath().toStdString();
		}
		FCEU_LoadLuaCode(s.c_str());
	}
#endif
	
	g_config->getOption("SDL.NewPPU", &newppu);
	g_config->getOption("SDL.Frameskip", &frameskip);

	return 0;
}

int  fceuWrapperClose( void )
{
	CloseGame();

	// exit the infrastructure
	// v2.0.5 (A1): KillSound() no longer waits for a probe that is still
	// running, so make sure there is none before SDL goes away.
	WaitSoundProbeIdle();
	fceu11::Kill();
	SDL_Quit();

	return 0;
}

int  fceuWrapperMemoryCleanup(void)
{
	FreeCDLog();

	close_nes_shm();

	if ( g_config )
	{
		delete g_config; g_config = NULL;
	}

	return 0;
}

/**
 * Update the video, audio, and input subsystems with the provided
 * video (XBuf) and audio (Buffer) information.
 */
void
FCEUD_Update(uint8 *XBuf,
	 int32 *Buffer,
	 int Count)
{
	int blitDone = 0;

	aviRecordAddAudioFrame( Buffer, Count );
	WriteSound(Buffer,Count);

	if ( !blitDone )
	{
		if (XBuf && (inited&4)) 
		{
			BlitScreen(XBuf); blitDone = 1;
		}
	}
}

static void DoFun(int frameskip, int periodic_saves)
{
	uint8 *gfx = 0;
	int32 *sound = 0;
	int32 ssize = 0;
	static int fskipc = 0;
	//static int opause = 0;

	// If TAS editor is engaged, check whether a seek frame is set.
	// If a seek is in progress, don't emulate past target frame.
	if ( tasWindowIsOpen() )
	{
		int runToFrameTarget;
	
		runToFrameTarget = PLAYBACK::getPauseFrame();

		if ( runToFrameTarget >= 0)
		{
			if ( currFrameCounter >= runToFrameTarget )
			{
				fceu11::SetEmulationPaused(EMULATIONPAUSED_PAUSED);
				return;
			}
		}
	}
    //TODO peroidic saves, working on it right now
    if (periodic_saves && FCEUD_GetTime() % PERIODIC_SAVE_INTERVAL < 30){
        fceu11::SaveStateFile(NULL, false);
    }
#ifdef FRAMESKIP
	fskipc = (fskipc + 1) % (frameskip + 1);
#endif

	if (NoWaiting || turbo) 
	{
		gfx = 0;
	}
	fceu11::Emulate(&gfx, &sound, &ssize, fskipc);
	FCEUD_Update(gfx, sound, ssize);

	//if(opause!=fceu11::IsEmulationPaused()) 
	//{
	//	opause=fceu11::IsEmulationPaused();
	//	SilenceSound(opause);
	//}
	
	emulatorCycleCount++;
}

static std::string lockFile;
static bool debugMutexLock = false;

void fceuWrapperLock(const char *filename, int line, const char *func)
{
	fceuWrapperLock();

	if ( debugMutexLock )
	{
		char txt[32];

		if ( mutexLocks.load(std::memory_order_acquire) > 1 )
		{
			printf("Recursive Lock:%i\n", mutexLocks.load(std::memory_order_acquire) );
			printf("Already Locked By: %s\n", lockFile.c_str() );
			printf("Requested By: %s:%i - %s\n", filename, line, func );
		}
		snprintf( txt, sizeof(txt), ":%i - ", line );
		lockFile.assign(filename);
		lockFile.append(txt);
		lockFile.append(func);
	}
}

void fceuWrapperLock(void)
{
	mutexPending.fetch_add(1, std::memory_order_relaxed);
	if ( consoleWindow != NULL )
	{
		consoleWindow->mutex->lock();
	}
	mutexPending.fetch_sub(1, std::memory_order_relaxed);
	mutexLocks.fetch_add(1, std::memory_order_acq_rel);
}

bool fceuWrapperTryLock(const char *filename, int line, const char *func, int timeout)
{
	bool lockAcq = false;

	lockAcq = fceuWrapperTryLock( timeout );

	if ( lockAcq && debugMutexLock)
	{
		char txt[32];
		snprintf( txt, sizeof(txt), ":%i - ", line );
		lockFile.assign(filename);
		lockFile.append(txt);
		lockFile.append(func);
	}
	return lockAcq;
}

bool fceuWrapperTryLock(int timeout)
{
	bool lockAcq = false;

	mutexPending.fetch_add(1, std::memory_order_relaxed);
	if ( consoleWindow != NULL )
	{
		lockAcq = consoleWindow->mutex->tryLock( timeout );
	}
	mutexPending.fetch_sub(1, std::memory_order_relaxed);

	if ( lockAcq )
	{
		mutexLocks.fetch_add(1, std::memory_order_acq_rel);
	}
	return lockAcq;
}

void fceuWrapperUnLock(void)
{
	if ( mutexLocks.load(std::memory_order_acquire) > 0 )
	{
		mutexLocks.fetch_sub(1, std::memory_order_acq_rel);
		if ( consoleWindow != NULL )
		{
			consoleWindow->mutex->unlock();
		}
	}
	else
	{
		printf("Error: Mutex is Already UnLocked\n");
		//abort(); // Uncomment to catch a stack trace
	}
}

bool fceuWrapperIsLocked(void)
{
	return mutexLocks.load(std::memory_order_acquire) > 0;
}

static std::vector<int32_t> s_gbaAudio;
// The session state as of the last frame, so the re-configure above runs once
// per transition instead of every frame. Emulation thread only, like the rest
// of what is in this file.
static bool g_gbaSessionActive = false;

// v2.0 S2-b4 stage 3'. Everything the GBA needs from the sound device, done
// where the device is.
//
// The core cannot do any of this: `WriteSound`, the negotiated sample rate and
// the host volume are all in the Qt driver layer, and `gba_load.cpp` is in the
// core library. Reaching across would put the driver into `fceux11_core`'s
// link graph and break the four F11QA test executables, which link the core
// without the driver. So the core hands out samples and this file pushes them.
//
// Two things happen here, deliberately in different places:
//
//  * **On a session flip**: the rate, the volume and the pacing target. All
//    three are properties of the *session*, not of a frame, and re-applying
//    them every frame would both waste work and make them impossible to reason
//    about. The flip is detected by comparing against last frame's value, so
//    loading a .gba and later loading a .nes each get exactly one re-configure.
//
//  * **Every frame**: the drain, because the sample count is fractional and
//    changes frame to frame.
static void fceuWrapper_sync_gba_audio(bool active)
{
	// The device's rate, not the configured one: `InitSound` falls back to a
	// supported value when asked for something it cannot open, and the core's
	// resampler has to be built around what was actually opened.
	//
	// v2.0.5 (stage 3): only on the true edge. The false edge is a GBA
	// session ending -- there is no GBA resampler left to configure, and the
	// Rust core's configure call must not run for a machine that is not
	// active.
	if (active)
	{
		fceu11_gba_configure_audio(FCEUD_GetSoundRate(),
		                          static_cast<uint32>(FSettings.SoundVolume));
	}

	// The pacing target. A GBA frame is 59.7275 fps where NTSC is 60.098823;
	// leaving the video system's rate in force would run the machine 0.62% fast,
	// which is a drift of about 26 ms a second -- the exact thing the fractional
	// audio accumulator exists to prevent, arriving through the timing side
	// instead of the sample-count side.
	//
	// v2.0.5 (stage 3): the false edge hands the base rate back (0.0 clears
	// the override). This edge used to be unreachable: the only caller sat
	// inside `if (fceu11_gba_active())`, so a GBA session ending left the
	// override pinned at 59.7275 and every NES session afterwards was paced
	// 0.618% slow until the process exited. RefreshThrottleFPS() reads the
	// override but never clears it.
	SetThrottleBaseRateOverride(active ? fceu11_gba_base_rate() : 0.0);
}

int  fceuWrapperUpdate( void )
{
	bool lock_acq;
	static bool mutexLockFail = false;
	// hotfix1 P2-10 (H-24): progressive backoff for the GUI-owns-lock
	// path. When the GUI thread holds the lock for a sustained period
	// (e.g. a heavy file dialog or a long debugger pause) the emulator
	// thread otherwise wakes every 16 ms, fails fceuWrapperTryLock,
	// sleeps 16 ms, and immediately retries — a busy-wait that wastes
	// CPU and starves other processes. Track consecutive misses and
	// double the sleep (capped at 256 ms) until the GUI eventually
	// releases the lock, at which point the counter resets.
	static int  consecutiveLockMisses = 0;
	constexpr int kMinSleepMs = 16;
	constexpr int kMaxSleepMs = 256;

	// If a request is pending,
	// sleep to allow request to be serviced.
	if ( mutexPending.load(std::memory_order_acquire) > 0 )
	{
		msleep( 16 );
	}

	lock_acq = fceuWrapperTryLock( __FILE__, __LINE__, __func__ );

	if ( !lock_acq )
	{
		if ( GameInfo )
		{
			if ( !mutexLockFail )
			{
				printf("Warning: Emulator Thread Failed to Acquire Mutex - GUI has Lock\n");
			}
			mutexLockFail = true;
		}

		// Progressive backoff: 16, 32, 64, 128, 256, 256, 256, ...
		int sleepMs = kMinSleepMs;
		if (consecutiveLockMisses > 0) {
			sleepMs = kMinSleepMs << consecutiveLockMisses;
			if (sleepMs > kMaxSleepMs) sleepMs = kMaxSleepMs;
			if (sleepMs <= 0) sleepMs = kMaxSleepMs; // shift overflow guard
		}
		consecutiveLockMisses++;
		msleep( sleepMs );

		return -1;
	}
	consecutiveLockMisses = 0;
	mutexLockFail = false;
	emulatorHasMutex.store(true, std::memory_order_release);

	if ( GameInfo )
	{
		// v2.0.4 V15: snapshot the GUI-written gamepad state for this frame.
		// Must run here on the emulation thread, before the core step, so the
		// core's $4016 reads dereference a same-thread snapshot (JSreturnEmu)
		// instead of racing the GUI writer (JSreturnGui).
		emuThreadPollInputs();

		// v2.0 S2-b4 stage 1: the frame step branches on which machine is
		// active. A GBA session must not reach `DoFun`, which is hard-wired to
		// the NES core and its globals (`XBuf`, `WaveFinal`), and must not
		// reach the hex editor's memory read either -- it would be reporting a
		// NES address space for a machine that does not have one.
		//
		// No `signalFrameFinished()` in the GBA branch: that handshake exists to
		// tell the GUI a *new* frame is in the pool, and stage 1 puts nothing
		// there. The GUI's 120 Hz timer keeps repainting the cleared pool, which
		// is the black screen this stage ships. Stage 2 is what makes it carry
		// a picture.
		//
		// v2.0.5 (stage 3): the session flip is detected for BOTH directions,
		// outside the machine branch. It used to live inside the GBA-only
		// branch, so the false edge (a GBA session ending) never ran: the
		// throttle override stayed pinned at 59.7275 fps and every NES session
		// afterwards was paced 0.618% slow until the process exited. Running
		// the check here also means an interleaved NES session is observed, so
		// a second .gba load re-configures its audio (the rate or the volume
		// can have changed meanwhile) instead of relying on a stale flip flag.
		// A pure-NES session (never touching .gba) sees gbaActive == the
		// initial false and does nothing at all -- zero behaviour change.
		const bool gbaActive = fceu11_gba_active();
		if ( gbaActive != g_gbaSessionActive )
		{
			g_gbaSessionActive = gbaActive;
			fceuWrapper_sync_gba_audio(gbaActive);
		}

		if ( fceu11_gba_active() )
		{
			// The whole pad, read as raw key state and pushed in.
			//
			// Read from the **binding table**, not from `joy[]`. `joy[]` is
			// written by `UpdateGP` copying out of the NES controller port
			// register (`input.cpp:231`), and a GBA session does not run the NES
			// core, so nothing writes it and it stays zero -- which is why every
			// button that went through it was dead. Reading the binding table
			// directly is also what makes a rebind carry over: the keys below are
			// whatever port 1 is bound to right now, not a table frozen at
			// compile time.
			//
			// `GamePad[0].bmap` is indexed [config][button] and holds the
			// user's binding; `ButtType == BUTTC_KEYBOARD` distinguishes a
			// keyboard binding from a joystick axis or button, and only the
			// keyboard ones can be read through `getKeyState`. That is the same
			// test `DTestButton` applies one layer up.
			//
			// This runs on the emulation thread and reads a table the GUI thread
			// wrote, which is the same discipline `joy[]` already has.
			uint16_t pad = 0;
			{
				// Button order is `GamePadNames`: A, B, Select, Start, Up, Down,
				// Left, Right -- and the GBA bits are the same eight in the same
				// order, so the mapping below is positional. The remaining two
				// slots (8, 9) are handled separately below, as L and R.
				static const uint16_t kGbaBitForNesButton[GAMEPAD_NUM_BUTTONS] = {
					kGbaPadA, kGbaPadB, kGbaPadSelect, kGbaPadStart,
					kGbaPadUp, kGbaPadDown, kGbaPadLeft, kGbaPadRight,
					0, 0,
				};
				for (int config = 0; config < GamePad_t::NUM_CONFIG; config++)
				{
					for (int button = 0; button < 8; button++)
					{
						const uint16_t bit = kGbaBitForNesButton[button];
						if (bit == 0) continue;
						if (pad & bit) continue;   // an earlier config already set it
						if (testButtonBinding(&GamePad[0].bmap[config][button]) != 0)
						{
							pad |= bit;
						}
					}
				}

				// L and R come from the two NES buttons that have no NES
				// equivalent, rather than from hard-coded keys.
				//
				// They used to be read as Z and X directly, which meant two
				// things were true at once and neither was visible: the
				// bindings in the input dialog had no effect on them, and the
				// keys they did read were keys the NES side already uses --
				// Z and X are A and B on the default layout, so L was a second
				// A and R a second B. The dialog still calls them TurboA and
				// TurboB, which is a name the NES core has never consumed
				// (`JS` is built from the first eight buttons only), so
				// repurposing the two slots costs the NES side nothing.
				//
				// Read through `testButtonBinding` rather than
				// `getKeyState`, because a binding can be a joystick axis and
				// not only a key -- the same trap the d-pad fell into.
				for (int config = 0; config < GamePad_t::NUM_CONFIG; config++)
				{
					if ((pad & kGbaPadL) && (pad & kGbaPadR)) break;
					if (!(pad & kGbaPadL)
					    && testButtonBinding(&GamePad[0].bmap[config][8]) != 0)
					{
						pad |= kGbaPadL;
					}
					if (!(pad & kGbaPadR)
					    && testButtonBinding(&GamePad[0].bmap[config][9]) != 0)
					{
						pad |= kGbaPadR;
					}
				}
			}
			fceu11_gba_set_pad_state(pad);

			fceu11_gba_step_frame();

			// Drain this frame's audio. The count is whatever the core's
			// fractional accumulator says -- 738 or 739 at 44100 Hz, alternating
			// -- and `GetWriteSound()` is the only safe bound: `WriteSound`
			// consumes everything it is handed and blocks the emulation thread
			// when the ring is full.
			const uint32_t room = GetWriteSound();
			if ( (room > 0) && (s_gbaAudio.size() < room) )
			{
				s_gbaAudio.resize(room);
			}
			if ( room > 0 )
			{
				const uint32_t produced = fceu11_gba_audio(s_gbaAudio.data(), room);
				if ( produced > 0 )
				{
					WriteSound(s_gbaAudio.data(), static_cast<int>(produced));
				}
			}
		}		else
		{
			DoFun(frameskip, periodic_saves);

			hexEditorUpdateMemoryValues();

			// v2.0.8 C1 (P3): periodic battery-SRAM flush. Until now the
			// .sav file was written only when the game was closed
			// (iNESGI/UNIFGI GI_CLOSE), so a crash lost every byte the game
			// had written since it was loaded.
			//
			// This runs on the emulation thread inside the wrapper lock --
			// the same thread that writes the SaveGame buffers, so the
			// snapshot that gets written is consistent without taking any
			// extra lock. The GBA branch above is deliberately not involved:
			// GBA sessions have their own dirty-flag + rate-limited flush
			// (fceu11_gba_flush_battery), and they leave GameInfo null
			// anyway, which makes FCEU_FlushGameSave() a no-op.
			//
			// The interval is a wall-clock period (SDL.SRAMFlushInterval,
			// default 30 s, 0 = off), so turbo does not turn it into "N
			// frames" and hammer the disk.
			{
				static std::chrono::steady_clock::time_point sramFlushLast;
				static bool sramFlushArmed = false;
				int sramFlushInterval = 30;
				g_config->getOption("SDL.SRAMFlushInterval", &sramFlushInterval);
				if (fceux11::sram_flush_due(std::chrono::steady_clock::now(),
				                            sramFlushLast, sramFlushInterval,
				                            sramFlushArmed))
				{
					FCEU_FlushGameSave();
				}
			}
		}

		if ( consoleWindow && !fceu11_gba_active() )
		{
			consoleWindow->emulatorThread->signalFrameFinished();
		}
		fceuWrapperUnLock();

		emulatorHasMutex.store(false, std::memory_order_release);

#ifdef __FCEU_PROFILER_ENABLE__
		FCEU_profiler_log_thread_activity();
#endif
		// v2.0.5 (PERF-02): pace only when there is something to pace.
		// With no game loaded the frame-time constants are still zero
		// (RefreshThrottleFPS() runs on a ROM change), so SpeedThrottle()
		// returned immediately and this loop spun as fast as the wrapper
		// lock allowed -- taking and releasing the lock thousands of times
		// a second for no work at all.  With a game loaded the pacing is
		// unchanged.
		if ( GameInfo )
		{
			while ( SpeedThrottle() )
			{
				// Input device processing is in main thread
				// because to MAC OS X SDL2 requires it.
				//FCEUD_UpdateInput();
			}
		}
		else
		{
			msleep( 16 );
		}
	}
	else
	{
		fceuWrapperUnLock();

		emulatorHasMutex.store(false, std::memory_order_release);

#ifdef __FCEU_PROFILER_ENABLE__
		FCEU_profiler_log_thread_activity();
#endif
		msleep( 100 );
	}
	return 0;
}

