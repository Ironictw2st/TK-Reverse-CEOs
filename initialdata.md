INITAL_CEO_TABLE_POPULATE (multiple tables)

for characters
group = {
	ascii = key [in ceo_initial_datas_tables]
	record = {
		u32 = template manager [in ceo_initial_datas_tables, 0 = character_ceo_manager, 1 = faction_ceo_manager]
		setup stage = {
			group 0 = { unknown }
			group 1 = {
				ceo starting = { // for ceo_initial_data_active_ceos_tables
					ascii = active ceo 
					u32 = starting points delta
				}
				initial equipment = {
					// each group is a row in ceo_initial_data_equipments_tables
					group = { 
						u32 = target (0 = character_equipment)
						ascii = category
						ascii = equipped ceo
						u32 = slot index
					}
				}
			}
			group 2 = {
				ceo starting = { // separeate
						group = { //each group is a row in ceo_initial_data_active_ceos_tables (we do not need to recreate these multiple times) looks to be storage for: 3k_main_ceo_initial_data_equipment_permissions_unique_wood)
							ascii = active ceo
							u32 = starting point delta
						}
				}
			}
			group 3 = skip
			group 4 = { //traits
				group = {
						ascii = active ceo
						u32 = starting points delta 

				}
			}
			group 5 = { //gender
				group = {
					ascii = active ceo
					u32 = starting points delta
				}

			} 
			group 6 = { //protagnist ceo_initial_data_active_spawners_tables
				ascii = spawner
				u32 = starting points
			}
			group 7 = { //wealth ceo_initial_data_active_spawners_tables
				ascii = spawner
				u32 = starting points
			}
			group 8 = { //childhood ceo_initial_data_active_ceos_tables
				ascii = active ceo
				u32 = starting points delta
			}
			group 11 = { // ceo_initial_data_active_ceos_tables
				group = { // each is a row 
					ascii = active ceo
					u32 = starting points delta
				}

			}

			}
		}
	}


for factions
group = { 
	ascii = initial data key  [in ceo_initial_datas_tables]
	ceo record = {
		u32 = template manager (1 = faction_ceo_manager)
		group 1 = {
			for unique stages 
			ascii = active ceo
			u32 = starting value
		}
		group 2 = {
			setup stage = {
				ceo starting points = {
					3k_dlc05_ceo_initial_data_stage_faction_titles_all
				}
			}
		}
	} 
}