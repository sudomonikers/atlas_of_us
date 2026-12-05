//Occupations Graph: O*NET's occupations and the ones people add, each with what the work takes across the Atlas. The
//model, searching for occupations, asking for one and how far a person is from each requirement are in atlas.rs, the
//gates that screen what someone asks for in gates.rs, and the occupations closest to a person in profile.rs. See
//documentation/architecture/occupations.md
pub mod atlas;
mod gates;
pub mod profile;
