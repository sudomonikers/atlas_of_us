//A person's settings in the app, such as which intros they've seen and which notes they've turned off. They're kept on
//their account (atlas_shared::accounts), and a setting they've never changed reads as its default. They come with the
//person when they log in, create an account or check their session, and every module changes its settings through
//PATCH /auth/config
use atlas_shared::{accounts, store::{Item, Value, b}};
use axum::{Json, Router, extract::State, http::StatusCode, routing::patch};
use serde::{Deserialize, Serialize};

use crate::operations::auth::AuthUser;
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new().route("/", patch(update_config))
}

#[derive(Serialize, Deserialize, Default)]
pub struct Config {
    abilities_intro_seen: bool, //whether they've been through the story that opens Abilities
    personality_intro_seen: bool, //whether they've been through the story that opens Personality
    scene_start_note_hidden: bool, //whether they've turned off the note on getting the most out of a scene
    sms_reminders: bool, //whether they've agreed to reminders by text (the Terms of Service's text messages)
}

impl From<&Item> for Config {
    fn from(account: &Item) -> Self {
        Config {
            abilities_intro_seen: account.bool("abilitiesIntroSeen"),
            personality_intro_seen: account.bool("personalityIntroSeen"),
            scene_start_note_hidden: account.bool("sceneStartNoteHidden"),
            sms_reminders: account.bool("smsReminders"),
        }
    }
}

//the settings to change. Any left out keep their value, and a setting that doesn't exist is refused
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConfigChanges {
    abilities_intro_seen: Option<bool>,
    personality_intro_seen: Option<bool>,
    scene_start_note_hidden: Option<bool>,
    sms_reminders: Option<bool>,
}

//changes some of the logged in person's settings, and gives back all of them
async fn update_config(
    State(state): State<AppState>,
    user: AuthUser,
    Json(changes): Json<ConfigChanges>,
) -> Result<Json<Config>, (StatusCode, String)> {
    let internal = |e: &dyn std::fmt::Display| {
        tracing::error!("{e}");
        (StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong on our end. Please try again.".to_string())
    };
    let values: Vec<(&str, Value)> = [
        ("abilitiesIntroSeen", changes.abilities_intro_seen),
        ("personalityIntroSeen", changes.personality_intro_seen),
        ("sceneStartNoteHidden", changes.scene_start_note_hidden),
        ("smsReminders", changes.sms_reminders),
    ].into_iter().filter_map(|(name, value)| Some((name, b(value?)))).collect();
    let account = match values.is_empty() {
        true => accounts::get(&state.db, &user.person_id).await,
        false => accounts::set(&state.db, &user.person_id, &values).await,
    }.map_err(|e| internal(&e))?;
    let account = account.ok_or_else(atlas_shared::auth::expired)?;
    Ok(Json(Config::from(&account)))
}
