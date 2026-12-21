/* FCE Ultra - NES/Famicom Emulator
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
// v1.7 Phase F: Mmc3Cart lived here. MMC3 P2 moved mapper 4 to the Rust-backed
// Mmc3RustCart (src/mapper_mmc3_rust.h), and P3/P4 moved the remaining 40
// MMC3-family Init boards to the same Rust cart (no legacy M4Power delegation
// remains). This header is kept as an empty placeholder so stale includes fail
// loudly rather than silently.
