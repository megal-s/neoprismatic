Voxel game but I make it as moddable & modular as I can.

Made primarily using [Winit](https://crates.io/crates/winit), [WGPU](https://crates.io/crates/wgpu), and [Bevy](https://crates.io/crates/bevy)'s core ecs/app crates.

> Currently to test with specific content enabled you'll need to manually modify the enabled.toml file which can be found in your build directory. All entries within this enabled.toml must have their required dependencies specified and must exist within the mods folder.  
> *A blank enabled.toml file and hardcoded mod entries will be automatically generated at runtime if they do not already exist.*
> 
> **Example enabled.toml**
> ```toml
> # Any number of [[mods]] entries may be present, as long as they point to valid mods within the game's mods folder.
> [[mods]]
> mod_id = "prismatic_camera"
> source_id = "dev.megal"
> mod_version = "1.0.0"
> 
> [[mods]]
> mod_id = "prismatic_chunks"
> source_id = "dev.megal"
> mod_version = "1.0.0"
>
> [[mods]]
> mod_id = "prismatic_player"
> source_id = "dev.megal"
> mod_version = "1.0.0"
> ```
> 
> **Example of an entry pointed to** *(found at mods/prismatic_core_chunks/details.toml)*
> ```toml
> mod_id = "prismatic_core_chunks"
> source_id = "dev.megal"
> 
> mod_version = "1.0.0"
> api_version = "0.0.0"
> 
> license = "placeholder/undecided"
> 
> name = "Prismatic Core: Chunks"
> author = "Megal"
> description = "Adds chunk block functionality to the game."
> 
> icon = "icon.png"
> 
> [[dependencies]]
> # Since `required` is true we MUST include prismatic_core_camera within our enabled.toml. 
> required = true
> mod_id = "prismatic_core_camera"
> source_id = "dev.megal"
> # The enabled mod version does not have to match this value exactly, specifically it must:
> # 
> # Have an equal **major** version and have either:
> #  - A greater **minor** version and any **patch** version.
> #  - An equal **minor** version with an equal or greater **patch** version.
> mod_version = "1.0.0"
> ```