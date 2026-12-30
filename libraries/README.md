# Java helpers

[Sheep's build script](../tools/build-sheep.sh) uses the [Java CMake project](../tools/java/CMakeLists.txt) to build three JARs. The macOS app stores them in `Contents/Resources/jars`. A standalone launcher looks in the `jars` directory beside its executable.

- [JavaCheck.jar](javacheck/) reports the selected JVM's architecture, version and vendor. Sheep can also request its Java home.
- [NewLaunch.jar](launcher/) reads the [Rust engine's launch script](../launcher/minecraft-workspace/engine/src/launch/script.rs) from standard input. The `launch` command starts Minecraft. An `abort` command or end of input before `launch` cancels startup.
- [NewLaunchLegacy.jar](launcher/legacy/) supplies the additional classes used by the legacy launch mode.

The launcher helpers retain their original `org.prismlauncher` package names. See the [launcher license and linking exception](../THIRD_PARTY_NOTICES.md#launcher-librarieslauncher) for their terms.
