fn main() -> Result<(), Box<dyn std::error::Error>> {
    tonic_prost_build::configure()
        .build_server(true)

        // --- Common Messages ---
        // We moved Position and CardType here.
        .type_attribute("common.Position", "#[derive(serde::Serialize, serde::Deserialize)]")
        .type_attribute("common.WorldTime", "#[derive(serde::Serialize, serde::Deserialize)]")


        // --- Grid Messages (unchanged, but Position is gone) ---
        .type_attribute("grid.WorldUpdate", "#[derive(serde::Serialize, serde::Deserialize)]")
        .type_attribute("grid.PlaceCardResponse", "#[derive(serde::Serialize)]")
        .type_attribute("grid.PlaceCardResponse.result", "#[derive(serde::Serialize)]")
        .type_attribute("grid.PlaceCardSuccess", "#[derive(serde::Serialize)]")

        // --- User Messages (unchanged) ---
        .type_attribute("user.User", "#[derive(serde::Serialize, serde::Deserialize)]")
        .type_attribute("user.AuthResponse", "#[derive(serde::Serialize)]")
        .type_attribute("user.CardInventoryItem", "#[derive(serde::Serialize)]")
        .type_attribute("user.GetCardInventoryResponse", "#[derive(serde::Serialize)]")
        .type_attribute("user.UseCardResponse", "#[derive(serde::Serialize)]")
        .type_attribute("user.CurrencyItem", "#[derive(serde::Serialize)]")
        .type_attribute("user.GetCurrencyInventoryResponse", "#[derive(serde::Serialize)]")
        .type_attribute("user.UnclaimedReward", "#[derive(serde::Serialize)]")
        .type_attribute("user.GetUnclaimedRewardsResponse", "#[derive(serde::Serialize)]")
        .type_attribute("user.ClaimRewardsResponse", "#[derive(serde::Serialize)]")
        .type_attribute("user.CardDefinition", "#[derive(serde::Serialize)]")
        .type_attribute("user.GetCardDefinitionsResponse", "#[derive(serde::Serialize)]")
        .type_attribute("user.BuyCardResponse", "#[derive(serde::Serialize)]")
        .type_attribute("user.InventorySlot", "#[derive(serde::Serialize)]")
        .type_attribute("user.GetInitialGameStateResponse", "#[derive(serde::Serialize)]")
        .type_attribute("user.MoveItemResponse", "#[derive(serde::Serialize)]")

        // --- COMPILE ALL THREE ---
        .compile_protos(
            // CHANGED: Added common.proto
            &["definitions/common.proto", "definitions/user.proto", "definitions/grid.proto"],
            &["definitions/"],
        )?;
    Ok(())
}