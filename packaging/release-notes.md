Plotter-Studio turns images and vector graphics into G-code for a Prusa Core One converted into a pen plotter.

## Download

| System | File |
| --- | --- |
| Windows | `plotter-studio-windows-x86_64.exe`, start it directly, no installation |
| Linux | `plotter-studio-linux-x86_64.AppImage`, make it executable and start it |
| Linux, archive | `plotter-studio-linux-x86_64.tar.gz`, with `install.sh` for the application menu |

Windows may show a SmartScreen warning because the program is not signed. The Linux files need glibc 2.35 or newer (Ubuntu 22.04 and later).

## New in 0.2.0

- **English** interface, prompts and documentation
- **Guided plotting:** numbered steps on the printer display, from taking out the cassette to the finished drawing
- **Safer start:** homing only after you confirm that the cassette is out
- **Portrait tools:** remove the background, bring out eyes and mouth, all offline
- **Two methods in one image**, split by subject and background or with the brush
- **Pen library** shared by all projects
- **Better vector graphics:** covered lines are hidden, curves stay round when enlarged, effects for SVG, text and shapes

The guided steps have not been tested on a printer yet. Stay next to it for the first plot, especially while the pen touches the paper.
