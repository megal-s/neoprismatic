Voxel game actively in development being designed to be as **mod**ular as possible. This means making the game as much comprised of disablable/customizable modules wherever possible, in the form of modding\*.  
<sub>(*) Modding aspect here isnt *true* modding, since it will be tied to a scripting language\*\* <sup>(web assembly)</sup> and the api exposed to it.</sub>  
<sub>(**) While the game will definitely have modding\* via scripting I am actively considering giving users the option to attach `dll`/`so` files with an expanded api. If ever implemented this feature would be locked behind an explicit security warning to the user explaining why enabling the feature is a bad idea. These would likely come with the caveat that they'd they need a full game restart to be added/removed, but i'll see what I can do if the decision to implement these kinds of mods is made.</sub>  
<sub>(Extra Note) Modding isnt actually implemented yet and so everything is currently hardcoded, this is planned to change in the future where possible, though some parts may need to stay in pure rust for performance reasons.</sub>

<br look at this awesome break>

This project is made primarily using [Winit](https://crates.io/crates/winit), [WGPU](https://crates.io/crates/wgpu), and [Bevy](https://crates.io/crates/bevy)'s core ecs/app crates.

# Compiling

To compile please install rust via [rustup](https://rustup.rs/). Once you have done this you will also need to have the project's [proc macro crate](https://github.com/megal-s/neoprismatic_proc_macro) in a directory named `neoprismatic_proc_macro` within the same folder as the project itself.

> Your file structure should look something like:
> ```
> <Parent Folder>
>  ├─ neoprismatic
>  │   ├─ src
>  │   │   └─ [..]
>  │   └─ [..]
>  └─ neoprismatic_proc_macro
>      ├─ src
>      │   └─ [..]
>      └─ [..]
> ```

Once you have done the prior steps you can simply call `cargo build` or `cargo run` to run the project 

> Though it comes at the cost of longer compile times, unless you're forking or contributing to the project you will likely want to run the above commands with the `--release` flag for ***significantly*** increased performance.

> **Future note**: I'll probably either include the proc macro repo within this one as a sub-repository (whatever that is), or else just outright include the proc macro crate as a whole in a subfolder.

# Configuration

Currently to test with specific content enabled you'll need to manually modify the enabled.toml file found in your build directory.  
All entries within this file must be valid mods found within the mods folder (also in the build directory).

> *A blank enabled.toml file and hardcoded mod entries will be automatically generated at runtime if they do not already exist.*

> **Example enabled.toml**
> ```toml
> # Any number of [[mods]] entries may be present, as long as they point to valid mods within the game's mods folder.
> [[mods]]
> mod_id = "prismatic_block"
> source_id = "dev.megal"
> mod_version = "1.0.0"
>
> [[mods]]
> mod_id = "prismatic_camera"
> source_id = "dev.megal"
> mod_version = "1.0.0"
>
> [[mods]]
> mod_id = "prismatic_chunk"
> source_id = "dev.megal"
> mod_version = "1.0.0"
>
> [[mods]]
> mod_id = "prismatic_level"
> source_id = "dev.megal"
> mod_version = "1.0.0"
>
> [[mods]]
> mod_id = "prismatic_npc"
> source_id = "dev.megal"
> mod_version = "1.0.0"
>
> [[mods]]
> mod_id = "prismatic_player"
> source_id = "dev.megal"
> mod_version = "1.0.0"
> ```

> **Example mod entry** *(found at mods/prismatic_core_chunk/details.toml)*
> ```toml
> mod_id = "prismatic_core_chunk"
> source_id = "dev.megal"
> 
> mod_version = "1.0.0"
> api_version = "0.0.0"
> 
> license = "placeholder/undecided"
> 
> name = "Prismatic Core: Chunk"
> author = "Megal"
> # Weird formatting here is a toml multi-line string, this does not need to be split across lines.
> description = """
> Adds chunks to the game.
> 
> Chunks are 32^3 volumes of blocks that can be generated, saved, and loaded independently from one another"""
> 
> icon = "icon.png"
> 
> [[dependencies]]
> # Since `required` is true we MUST include prismatic_core_block within our enabled.toml. 
> required = true
> mod_id = "prismatic_core_block"
> source_id = "dev.megal"
> # The enabled mod version does not have to match this value exactly, specifically it must:
> # 
> # Have an equal **major** version and have either:
> #  - A greater **minor** version and any **patch** version.
> #  - An equal **minor** version with an equal or greater **patch** version.
> mod_version = "1.0.0"
>
> # Additional dependencies may be specified, though we'll omit the rest of the file.
> [...]
> ```