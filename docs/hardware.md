# How the launcher talks to the Claw

Measured on one MSI Claw 8 AI+ A2VM (Core Ultra 7 258V, BIOS `E1T52IMS.10B`). None of this is documented by MSI. The launcher checks the device name first (`device.rs`) and leaves these interfaces alone on any other device.

## Fan, temperature and charge limit: WMI `root\WMI`, class `MSI_ACPI`

Needs admin rights. Every method takes and returns 32 bytes (`Package_32`). Byte 0 of an answer is `01` on success. Code: `ec.rs`.

| Call | Meaning |
|---|---|
| `Get_Fan 0x01` / `0x02` | Two fan tables; bytes 2 to 8 are seven fan values in % |
| `Set_Fan [table, 0, 7 values]` | Writes one table; the launcher reads it back to check |
| `Get_Thermal 0x01` / `0x02` | Temperatures in °C that belong to the fan values |
| `Get_Temperature 0x00` | Byte 1: CPU temperature in °C |
| `Get_Data` / `Set_Data 0xD7` | Charge limit: `0x80` plus percent; without `0x80` the limit is off |

The launcher never invents a fan curve. "Quiet" and "Cool" are derived from MSI's own curve, and the original is saved before the first change and restored afterwards (`fan.rs`).

## Power: pipe `\\.\pipe\Command_Center`

Text commands to MSI's own background service, the same channel that MSI Quick Settings uses. No admin rights needed. Code: `msi.rs`.

- Modes: `userscenario_aiengine_set`, `userscenario_endurance_set`, `userscenario_manual_set`, `userscenario_get`
- Watts in manual mode: `manual_pl1_dc_set:<W>` (battery) and `manual_pl1_ac_set:<W>` (charger). The launcher only sends 8 to 30 W.

Sometimes the pipe stays busy for hours (`os error 231`). Ending `Command Center.exe` (it owns the pipe) and restarting the scheduled task `MSI_Center_M_Server` and then the service "MSI Foundation Service" fixes it. `msirepair.rs` does exactly that.

## Stick light: controller HID interface

Vendor interface `VID_0DB0&PID_1901&MI_01`, reports of 64 bytes, as in the Linux driver hid-msi. The launcher reads the lighting block at `0x024A` first, saves your own lighting, and only then writes. It never sends the command that stores data permanently. Code: `light.rs`.

## Claw button

The firmware raises the WMI event `MSI_Event`; the lowest byte of `MSIEvt` is `0x29` for a short press. MSI's software then opens an `msi-mcm:` link. The launcher registers itself for that link type under `HKCU\Software\Classes\msi-mcm`.

A press of the right "Quick Settings" key ends in `0x58`. MSI then opens its Game Bar widget, unless the value `OSDVer` in `HKLM\SOFTWARE\WOW6432Node\MSI\MSI Center M` is below 2. MSI writes 2 again after every press, so `quickkey.rs` holds the value at 1 while the launcher runs. This is off by default.

The MSI process behind the Claw button has admin rights and passes them on, and so does AnyFSE (a home app for the Windows full screen experience). If the launcher finds itself running with admin rights, it restarts without them (`deelevate.rs`), so games never inherit them.

## FPS

The stats task reads the `IDXGISwapChain_Present` events of the Windows event tracing provider Microsoft-Windows-DXGI. Nothing is injected into games. Code: `stats.rs`.
