use super::*;
use crate::symbols::{SYM_AUXILIARY_DATA, SYM_STYLE};

pub(super) struct WalkContext<'a> {
    pub entity_map: &'a HashMap<(u32, u32), &'a KfxEntity>,
    pub defined_eids: &'a HashSet<u32>,
    pub content_segment_utf16_lens: &'a HashMap<u32, Vec<usize>>,
    pub internal_eids: &'a HashSet<i64>,
    pub eid_text_utf16_lens: &'a HashMap<i64, usize>,
    pub section_storyline_resource_refs: &'a HashMap<u32, HashSet<u32>>,
    pub ext_res_to_raw: &'a HashMap<u32, u32>,
    pub saw_contains: bool,
    pub ref_count: usize,
    pub in_cem_entity_deps: bool,
}

impl<'a> KfxPreflightValidator<'a> {
    pub(super) fn walk_value(
        &self,
        val: &IonValue,
        referrer: &KfxEntity,
        ctx: &mut WalkContext<'_>,
        depth: usize,
    ) -> Result<(), ValidationError> {
        if depth > Self::MAX_VALIDATOR_DEPTH {
            return Err(ValidationError::RecursionLimitExceeded {
                depth,
                max: Self::MAX_VALIDATOR_DEPTH,
            });
        }

        match val {
            IonValue::Annotated(_annots, inner) => {
                self.walk_value(inner, referrer, ctx, depth + 1)?;
            }
            IonValue::List(items) => {
                for item in items {
                    self.walk_value(item, referrer, ctx, depth + 1)?;
                }
            }
            IonValue::Struct(fields) => {
                // Check 1: In styles ($157), field $4 ('name') is illegal
                if referrer.chunk_type == SYM_STYLE {
                    for (fid, fval) in fields {
                        if *fid == SYM_NAME {
                            let sym = match fval {
                                IonValue::Symbol(s) => *s,
                                _ => 0,
                            };
                            return Err(ValidationError::IllegalStyleNameField {
                                chunk_type: referrer.chunk_type,
                                eid: referrer.entity_id,
                                sym,
                                name: self.resolve_symbol_name(sym),
                            });
                        }
                    }
                }

                for (fid, fval) in fields {
                    ctx.ref_count += 1;
                    match *fid {
                        // $392 = nav_containers -> must be a list of symbols referencing $391 entities
                        SYM_NAV_CONTAINERS => {
                            self.validate_nav_containers_field(referrer, fval, ctx)?;
                        }

                        // Fragment symbol references (single symbol or $170 sections list)
                        SYM_SECTIONS => {
                            self.validate_symbol_fragment_ref::<true>(
                                referrer,
                                *fid,
                                "sections",
                                SYM_SECTION,
                                fval,
                                ctx,
                            )?;
                        }
                        SYM_SECTION_NAME => {
                            self.validate_symbol_fragment_ref::<false>(
                                referrer,
                                *fid,
                                "section_name",
                                SYM_SECTION,
                                fval,
                                ctx,
                            )?;
                        }
                        SYM_STORY_NAME => {
                            self.validate_symbol_fragment_ref::<false>(
                                referrer,
                                *fid,
                                "story_name",
                                SYM_STORYLINE,
                                fval,
                                ctx,
                            )?;
                        }
                        SYM_RESOURCE_NAME => {
                            self.validate_symbol_fragment_ref::<false>(
                                referrer,
                                *fid,
                                "resource_name",
                                SYM_EXTERNAL_RESOURCE,
                                fval,
                                ctx,
                            )?;
                        }
                        SYM_STYLE => {
                            self.validate_symbol_fragment_ref::<false>(
                                referrer, *fid, "style", SYM_STYLE, fval, ctx,
                            )?;
                        }
                        SYM_BACKDROP_STYLE => {
                            self.validate_symbol_fragment_ref::<false>(
                                referrer,
                                *fid,
                                "backdrop_style",
                                SYM_STYLE,
                                fval,
                                ctx,
                            )?;
                        }
                        SYM_ICON => {
                            self.validate_symbol_fragment_ref::<false>(
                                referrer,
                                *fid,
                                "icon",
                                SYM_EXTERNAL_RESOURCE,
                                fval,
                                ctx,
                            )?;
                        }
                        SYM_LINK_TO => {
                            self.validate_symbol_fragment_ref::<false>(
                                referrer, *fid, "link_to", SYM_ANCHOR, fval, ctx,
                            )?;
                        }
                        SYM_LINK_VISITED_STYLE => {
                            self.validate_symbol_fragment_ref::<false>(
                                referrer,
                                *fid,
                                "link_visited_style",
                                SYM_STYLE,
                                fval,
                                ctx,
                            )?;
                        }
                        SYM_LINK_UNVISITED_STYLE => {
                            self.validate_symbol_fragment_ref::<false>(
                                referrer,
                                *fid,
                                "link_unvisited_style",
                                SYM_STYLE,
                                fval,
                                ctx,
                            )?;
                        }

                        // $145 = content reference inside storyline ($259) -> { name: $4 (145 sym), index: $403 (int) }
                        SYM_CONTENT => {
                            self.validate_storyline_content_ref(referrer, fval, ctx)?;
                        }

                        // $165 = location in $164 -> String URI referencing container path (e.g. "resource/{id}")
                        SYM_LOCATION => {
                            self.validate_external_resource_location(referrer, fval, ctx)?;
                        }

                        // $246 = target_position in navigation -> { id: $155 (int EID), offset: $143 }
                        SYM_TARGET_POSITION => {
                            self.validate_target_position_field(referrer, fval, ctx)?;
                        }

                        // $181 = contains in container_entity_map ($419)
                        SYM_CONTAINS => {
                            self.validate_cem_contains_field(referrer, fval, ctx)?;
                        }

                        // $253 = entity_dependencies in container_entity_map ($419)
                        SYM_ENTITY_DEPENDENCIES => {
                            self.validate_cem_entity_dependencies_field(referrer, fval, ctx)?;
                            if referrer.chunk_type == SYM_CONTAINER_ENTITY_MAP {
                                let prev = ctx.in_cem_entity_deps;
                                ctx.in_cem_entity_deps = true;
                                let walk_res = self.walk_value(fval, referrer, ctx, depth + 1);
                                ctx.in_cem_entity_deps = prev;
                                walk_res?;
                                continue;
                            }
                        }

                        // $254 = mandatory_dependencies, $255 = optional_dependencies in container_entity_map ($419)
                        SYM_MANDATORY_DEPENDENCIES | SYM_OPTIONAL_DEPENDENCIES => {
                            if !ctx.in_cem_entity_deps {
                                self.validate_cem_dep_list_field(referrer, *fid, fval, ctx)?;
                            }
                        }

                        // $142 = style_events -> verify ALL style event offsets, positive lengths, and UTF-16 bounds
                        SYM_STYLE_EVENTS => {
                            self.validate_style_events_field(referrer, fields, fval, ctx)?;
                        }

                        // $617 = yj.note in auxiliary_data ($597)
                        SYM_YJ_NOTE if referrer.chunk_type == SYM_AUXILIARY_DATA => {
                            Self::validate_yj_note_list(referrer, fval)?;
                        }

                        // $19 = text_color inside $157 (style) -> Int 0..=0x00FF_FFFF (24-bit RGB)
                        SYM_TEXT_COLOR if referrer.chunk_type == SYM_STYLE => {
                            Self::validate_text_color_field(referrer, fval)?;
                        }

                        _ => {}
                    }

                    // Recurse into child value
                    self.walk_value(fval, referrer, ctx, depth + 1)?;
                }
            }
            _ => {}
        }

        Ok(())
    }

    fn validate_nav_containers_field(
        &self,
        referrer: &KfxEntity,
        fval: &IonValue,
        ctx: &WalkContext<'_>,
    ) -> Result<(), ValidationError> {
        let (ct, eid) = (referrer.chunk_type, referrer.entity_id);
        let IonValue::List(container_items) = fval else {
            return Err(Self::illegal_field(
                ct,
                eid,
                SYM_NAV_CONTAINERS,
                "nav_containers",
                format!(
                    "Field 'nav_containers' ($392) must be a List, found {:?}",
                    fval
                ),
            ));
        };
        for item in container_items {
            match item {
                IonValue::Symbol(target_sym) => {
                    if *target_sym == 0
                        || !ctx
                            .entity_map
                            .contains_key(&(SYM_NAV_CONTAINER, *target_sym))
                    {
                        return Err(self.missing_fragment(
                            referrer,
                            SYM_NAV_CONTAINERS,
                            "nav_containers",
                            *target_sym,
                            SYM_NAV_CONTAINER,
                        ));
                    }
                }
                IonValue::Struct(_) | IonValue::Annotated(_, _) => {
                    return Err(ValidationError::InlinedNavContainer {
                        referrer_chunk: ct,
                        referrer_eid: eid,
                    });
                }
                other => {
                    return Err(Self::illegal_field(
                        ct,
                        eid,
                        SYM_NAV_CONTAINERS,
                        "nav_containers",
                        format!(
                            "'nav_containers' ($392) items must be Symbols referencing $391 entities, found {:?}",
                            other
                        ),
                    ));
                }
            }
        }
        Ok(())
    }

    #[inline]
    fn validate_symbol_fragment_ref<const IS_LIST: bool>(
        &self,
        referrer: &KfxEntity,
        field_id: u32,
        field_name: &str,
        expected_chunk: u32,
        fval: &IonValue,
        ctx: &WalkContext<'_>,
    ) -> Result<(), ValidationError> {
        let (ct, eid) = (referrer.chunk_type, referrer.entity_id);
        let check_sym = |target_sym: u32| -> Result<(), ValidationError> {
            if target_sym == 0 || !ctx.entity_map.contains_key(&(expected_chunk, target_sym)) {
                return Err(self.missing_fragment(
                    referrer,
                    field_id,
                    field_name,
                    target_sym,
                    expected_chunk,
                ));
            }
            Ok(())
        };
        if IS_LIST {
            let IonValue::List(items) = fval else {
                return Err(Self::illegal_field(
                    ct,
                    eid,
                    field_id,
                    field_name,
                    format!(
                        "Field '{}' (${}) must be a List of Symbols, found {:?}",
                        field_name, field_id, fval
                    ),
                ));
            };
            for item in items {
                let IonValue::Symbol(target_sym) = item else {
                    return Err(Self::illegal_field(
                        ct,
                        eid,
                        field_id,
                        field_name,
                        format!(
                            "Field '{}' (${}) items must be Symbols referencing chunk_type {}, found {:?}",
                            field_name, field_id, expected_chunk, item
                        ),
                    ));
                };
                check_sym(*target_sym)?;
            }
            Ok(())
        } else {
            let IonValue::Symbol(target_sym) = fval else {
                return Err(Self::illegal_field(
                    ct,
                    eid,
                    field_id,
                    field_name,
                    format!(
                        "Field '{}' (${}) must be a Symbol, found {:?}",
                        field_name, field_id, fval
                    ),
                ));
            };
            check_sym(*target_sym)
        }
    }

    fn validate_storyline_content_ref(
        &self,
        referrer: &KfxEntity,
        fval: &IonValue,
        ctx: &WalkContext<'_>,
    ) -> Result<(), ValidationError> {
        if referrer.chunk_type != SYM_STORYLINE {
            return Ok(());
        }
        let eid = referrer.entity_id;
        let IonValue::Struct(ref_fields) = fval else {
            return Err(Self::illegal_field(
                SYM_STORYLINE,
                eid,
                SYM_CONTENT,
                "content",
                "Field 'content' ($145) in storyline ($259) must be a Struct",
            ));
        };
        let c = EntityCtx::new(
            SYM_STORYLINE,
            referrer.entity_id,
            "Storyline content reference ($145)",
        );
        let chunk_sym = c.req_nonzero_sym(ref_fields, SYM_NAME, "name")?;
        let Some(segs) = ctx.content_segment_utf16_lens.get(&chunk_sym) else {
            return Err(self.missing_fragment(
                referrer,
                SYM_CONTENT,
                "content",
                chunk_sym,
                SYM_CONTENT,
            ));
        };
        let len = segs.len();
        match Self::find_field(ref_fields, SYM_INDEX) {
            Some(IonValue::Int(idx)) if usize::try_from(*idx).is_ok_and(|u| u < len) => Ok(()),
            other => Err(Self::illegal_field(
                SYM_STORYLINE,
                eid,
                SYM_INDEX,
                "index",
                format!(
                    "Storyline content index ($403) out of bounds for content chunk {} (len {}), found {:?}",
                    chunk_sym, len, other
                ),
            )),
        }
    }

    fn validate_external_resource_location(
        &self,
        referrer: &KfxEntity,
        fval: &IonValue,
        ctx: &WalkContext<'_>,
    ) -> Result<(), ValidationError> {
        if referrer.chunk_type != SYM_EXTERNAL_RESOURCE {
            return Ok(());
        }
        let eid = referrer.entity_id;
        let IonValue::String(raw_path) = fval else {
            return Err(Self::illegal_field(
                SYM_EXTERNAL_RESOURCE,
                eid,
                SYM_LOCATION,
                "location",
                format!(
                    "Field 'location' ($165) in external_resource ($164) must be a String URI path ('resource/...'), found {:?}",
                    fval
                ),
            ));
        };
        let Some(syms) = self.symbols else {
            return Err(Self::illegal_field(
                SYM_EXTERNAL_RESOURCE,
                eid,
                SYM_LOCATION,
                "location",
                "Cannot validate external_resource location ($165) without local symbol table",
            ));
        };
        let Some(target_sym) = syms.get_id(raw_path) else {
            return Err(Self::illegal_field(
                SYM_EXTERNAL_RESOURCE,
                eid,
                SYM_LOCATION,
                "location",
                format!(
                    "External resource location '{}' is not interned in local symbol table",
                    raw_path
                ),
            ));
        };
        if !ctx.entity_map.contains_key(&(SYM_BC_RAW_MEDIA, target_sym)) {
            return Err(self.missing_fragment(
                referrer,
                SYM_LOCATION,
                "location",
                target_sym,
                SYM_BC_RAW_MEDIA,
            ));
        }
        Ok(())
    }

    fn validate_target_position_field(
        &self,
        referrer: &KfxEntity,
        fval: &IonValue,
        ctx: &WalkContext<'_>,
    ) -> Result<(), ValidationError> {
        if !matches!(
            referrer.chunk_type,
            SYM_BOOK_NAVIGATION | SYM_NAV_CONTAINER | SYM_NAV_UNIT
        ) {
            return Ok(());
        }
        let (ct, eid) = (referrer.chunk_type, referrer.entity_id);
        let IonValue::Struct(pos_fields) = fval else {
            return Err(Self::illegal_field(
                ct,
                eid,
                SYM_TARGET_POSITION,
                "target_position",
                format!(
                    "Field 'target_position' ($246) must be a Struct, found {:?}",
                    fval
                ),
            ));
        };
        let id_val = Self::find_field(pos_fields, SYM_ID).ok_or_else(|| {
            Self::illegal_field(
                ct,
                eid,
                SYM_TARGET_POSITION,
                "target_position",
                "Field 'target_position' ($246) missing required 'id' ($155)",
            )
        })?;
        let target_eid = match id_val {
            IonValue::Int(v) if *v >= i64::from(FIRST_LOCAL_SYMBOL_ID) => *v,
            other => {
                return Err(Self::illegal_field(
                    ct,
                    eid,
                    SYM_TARGET_POSITION,
                    "target_position",
                    format!("Invalid target_position id ($155): {:?}", other),
                ));
            }
        };
        if !ctx.internal_eids.contains(&target_eid) {
            return Err(Self::illegal_field(
                ct,
                eid,
                SYM_TARGET_POSITION,
                "target_position",
                format!("Dangling navigation target_position EID {}", target_eid),
            ));
        }
        if let Some(off_val) = Self::find_field(pos_fields, SYM_OFFSET) {
            Self::check_utf16_offset(
                ct,
                eid,
                off_val,
                target_eid,
                ctx.eid_text_utf16_lens,
                "Navigation target_position offset",
            )?;
        }
        Ok(())
    }

    #[inline]
    fn validate_symbol_list_field<const IS_CONTAINS: bool>(
        &self,
        referrer: &KfxEntity,
        fid: u32,
        fname: &str,
        fval: &IonValue,
        ctx: &WalkContext<'_>,
        mut on_sym: impl FnMut(u32),
    ) -> Result<(), ValidationError> {
        let eid = referrer.entity_id;
        let IonValue::List(items) = fval else {
            return Err(Self::illegal_field(
                SYM_CONTAINER_ENTITY_MAP,
                eid,
                fid,
                fname,
                format!("'{}' (${}) must be a List, found {:?}", fname, fid, fval),
            ));
        };
        for item in items {
            let IonValue::Symbol(target_sym) = item else {
                return Err(Self::illegal_field(
                    SYM_CONTAINER_ENTITY_MAP,
                    eid,
                    fid,
                    fname,
                    format!(
                        "'{}' (${}) items must be Symbols, found {:?}",
                        fname, fid, item
                    ),
                ));
            };
            if *target_sym == SINGLETON_ID {
                return Err(Self::illegal_field(
                    SYM_CONTAINER_ENTITY_MAP,
                    eid,
                    fid,
                    fname,
                    format!(
                        "Singleton ID ${} must not appear in '{}' (${})",
                        SINGLETON_ID, fname, fid
                    ),
                ));
            }
            if *target_sym == 0 || !ctx.defined_eids.contains(target_sym) {
                return Err(if IS_CONTAINS {
                    ValidationError::PhantomSymbolInContains {
                        sym: *target_sym,
                        name: self.resolve_symbol_name(*target_sym),
                    }
                } else {
                    self.missing_fragment(referrer, fid, fname, *target_sym, 0)
                });
            }
            on_sym(*target_sym);
        }
        Ok(())
    }

    fn validate_cem_contains_field(
        &self,
        referrer: &KfxEntity,
        fval: &IonValue,
        ctx: &mut WalkContext<'_>,
    ) -> Result<(), ValidationError> {
        if referrer.chunk_type != SYM_CONTAINER_ENTITY_MAP {
            return Ok(());
        }
        ctx.saw_contains = true;
        let mut contains_set = HashSet::new();
        self.validate_symbol_list_field::<true>(
            referrer,
            SYM_CONTAINS,
            "contains",
            fval,
            ctx,
            |sym| {
                contains_set.insert(sym);
            },
        )?;
        for ent in self.entities {
            if ent.entity_id != SINGLETON_ID && !contains_set.contains(&ent.entity_id) {
                return Err(ValidationError::MissingFromContains {
                    chunk_type: ent.chunk_type,
                    eid: ent.entity_id,
                    name: self.resolve_symbol_name(ent.entity_id),
                });
            }
        }
        Ok(())
    }

    fn validate_cem_entity_dependencies_field(
        &self,
        referrer: &KfxEntity,
        fval: &IonValue,
        ctx: &WalkContext<'_>,
    ) -> Result<(), ValidationError> {
        if referrer.chunk_type != SYM_CONTAINER_ENTITY_MAP {
            return Ok(());
        }
        let eid = referrer.entity_id;
        let IonValue::List(dep_entries) = fval else {
            return Err(Self::illegal_field(
                SYM_CONTAINER_ENTITY_MAP,
                eid,
                SYM_ENTITY_DEPENDENCIES,
                "entity_dependencies",
                format!(
                    "'entity_dependencies' ($253) in container_entity_map ($419) must be a List, found {:?}",
                    fval
                ),
            ));
        };

        let mut declared_sec_mand_deps: HashMap<u32, HashSet<u32>> = HashMap::new();
        let mut declared_ext_mand_deps: HashMap<u32, HashSet<u32>> = HashMap::new();

        for entry in dep_entries {
            let IonValue::Struct(dfields) = entry else {
                return Err(Self::illegal_field(
                    SYM_CONTAINER_ENTITY_MAP,
                    eid,
                    SYM_ENTITY_DEPENDENCIES,
                    "entity_dependencies",
                    format!(
                        "'entity_dependencies' ($253) entries must be Structs, found {:?}",
                        entry
                    ),
                ));
            };
            let src_sym = match Self::find_field(dfields, SYM_ID) {
                Some(IonValue::Symbol(s)) => *s,
                other => {
                    return Err(Self::illegal_field(
                        SYM_CONTAINER_ENTITY_MAP,
                        eid,
                        SYM_ENTITY_DEPENDENCIES,
                        "entity_dependencies",
                        format!(
                            "'entity_dependencies' ($253) entry requires Symbol 'id' ($155), found {:?}",
                            other
                        ),
                    ));
                }
            };
            if src_sym == SINGLETON_ID || !ctx.defined_eids.contains(&src_sym) {
                return Err(self.missing_fragment(
                    referrer,
                    SYM_ENTITY_DEPENDENCIES,
                    "entity_dependencies",
                    src_sym,
                    0,
                ));
            }

            let is_section = ctx.entity_map.contains_key(&(SYM_SECTION, src_sym));
            let is_ext_res = ctx
                .entity_map
                .contains_key(&(SYM_EXTERNAL_RESOURCE, src_sym));

            if let Some(mand_val) = Self::find_field(dfields, SYM_MANDATORY_DEPENDENCIES) {
                self.validate_cem_dep_list_field(
                    referrer,
                    SYM_MANDATORY_DEPENDENCIES,
                    mand_val,
                    ctx,
                )?;
                if let IonValue::List(mand_syms) = mand_val {
                    for item in mand_syms {
                        let IonValue::Symbol(target_sym) = item else {
                            continue;
                        };
                        if is_section {
                            if !ctx
                                .entity_map
                                .contains_key(&(SYM_EXTERNAL_RESOURCE, *target_sym))
                            {
                                return Err(self.missing_fragment(
                                    referrer,
                                    SYM_MANDATORY_DEPENDENCIES,
                                    "mandatory_dependencies",
                                    *target_sym,
                                    SYM_EXTERNAL_RESOURCE,
                                ));
                            }
                            if let Some(story_res_set) =
                                ctx.section_storyline_resource_refs.get(&src_sym)
                                && !story_res_set.contains(target_sym)
                            {
                                return Err(Self::illegal_field(
                                    SYM_CONTAINER_ENTITY_MAP,
                                    eid,
                                    SYM_MANDATORY_DEPENDENCIES,
                                    "mandatory_dependencies",
                                    format!(
                                        "Section '{}' declares mandatory image dependency '{}' (${}) not referenced by its storyline",
                                        self.resolve_symbol_name(src_sym),
                                        self.resolve_symbol_name(*target_sym),
                                        target_sym
                                    ),
                                ));
                            }
                            declared_sec_mand_deps
                                .entry(src_sym)
                                .or_default()
                                .insert(*target_sym);
                        } else if is_ext_res {
                            if !ctx
                                .entity_map
                                .contains_key(&(SYM_BC_RAW_MEDIA, *target_sym))
                            {
                                return Err(self.missing_fragment(
                                    referrer,
                                    SYM_MANDATORY_DEPENDENCIES,
                                    "mandatory_dependencies",
                                    *target_sym,
                                    SYM_BC_RAW_MEDIA,
                                ));
                            }
                            declared_ext_mand_deps
                                .entry(src_sym)
                                .or_default()
                                .insert(*target_sym);
                        }
                    }
                }
            }

            if let Some(opt_val) = Self::find_field(dfields, SYM_OPTIONAL_DEPENDENCIES) {
                self.validate_cem_dep_list_field(
                    referrer,
                    SYM_OPTIONAL_DEPENDENCIES,
                    opt_val,
                    ctx,
                )?;
                if is_section && let IonValue::List(opt_syms) = opt_val {
                    for item in opt_syms {
                        if let IonValue::Symbol(target_sym) = item
                            && !ctx.entity_map.contains_key(&(SYM_ANCHOR, *target_sym))
                        {
                            return Err(self.missing_fragment(
                                referrer,
                                SYM_OPTIONAL_DEPENDENCIES,
                                "optional_dependencies",
                                *target_sym,
                                SYM_ANCHOR,
                            ));
                        }
                    }
                }
            }
        }

        for (&sec_sym, story_res_set) in ctx.section_storyline_resource_refs {
            for &res_sym in story_res_set {
                if !declared_sec_mand_deps
                    .get(&sec_sym)
                    .is_some_and(|deps| deps.contains(&res_sym))
                {
                    return Err(Self::illegal_field(
                        SYM_CONTAINER_ENTITY_MAP,
                        eid,
                        SYM_MANDATORY_DEPENDENCIES,
                        "mandatory_dependencies",
                        format!(
                            "Section '{}' storyline references external_resource '{}' (${}) missing from container_entity_map ($419) mandatory_dependencies ($254)",
                            self.resolve_symbol_name(sec_sym),
                            self.resolve_symbol_name(res_sym),
                            res_sym
                        ),
                    ));
                }
            }
        }

        for (&ext_sym, &raw_sym) in ctx.ext_res_to_raw {
            if !declared_ext_mand_deps
                .get(&ext_sym)
                .is_some_and(|deps| deps.contains(&raw_sym))
            {
                return Err(Self::illegal_field(
                    SYM_CONTAINER_ENTITY_MAP,
                    eid,
                    SYM_MANDATORY_DEPENDENCIES,
                    "mandatory_dependencies",
                    format!(
                        "External resource '{}' (${}) is missing mandatory_dependencies ($254) entry for bcRawMedia '{}' (${})",
                        self.resolve_symbol_name(ext_sym),
                        ext_sym,
                        self.resolve_symbol_name(raw_sym),
                        raw_sym
                    ),
                ));
            }
        }

        Ok(())
    }

    fn validate_cem_dep_list_field(
        &self,
        referrer: &KfxEntity,
        fid: u32,
        fval: &IonValue,
        ctx: &WalkContext<'_>,
    ) -> Result<(), ValidationError> {
        if referrer.chunk_type != SYM_CONTAINER_ENTITY_MAP {
            return Ok(());
        }
        let fname = if fid == SYM_MANDATORY_DEPENDENCIES {
            "mandatory_dependencies"
        } else {
            "optional_dependencies"
        };
        self.validate_symbol_list_field::<false>(referrer, fid, fname, fval, ctx, |_| {})
    }

    fn validate_style_events_field(
        &self,
        referrer: &KfxEntity,
        fields: &[(u32, IonValue)],
        fval: &IonValue,
        ctx: &WalkContext<'_>,
    ) -> Result<(), ValidationError> {
        let IonValue::List(events) = fval else {
            return Err(Self::illegal_field(
                referrer.chunk_type,
                referrer.entity_id,
                SYM_STYLE_EVENTS,
                "style_events",
                format!(
                    "Field 'style_events' ($142) must be a List, found {:?}",
                    fval
                ),
            ));
        };
        let text_utf16_len =
            Self::resolve_content_ref_utf16_len(fields, ctx.content_segment_utf16_lens)
                .or_else(|| {
                    Self::find_field(fields, SYM_ID).and_then(|v| match v {
                        IonValue::Int(eid) => ctx.eid_text_utf16_lens.get(eid).copied(),
                        _ => None,
                    })
                })
                .or_else(|| {
                    (referrer.chunk_type == SYM_STORYLINE && !events.is_empty()).then_some(0)
                });
        Self::validate_all_style_events(referrer, events, text_utf16_len)
    }

    fn validate_text_color_field(
        referrer: &KfxEntity,
        fval: &IonValue,
    ) -> Result<(), ValidationError> {
        match fval {
            IonValue::Int(rgb) if (0..=0x00FF_FFFF).contains(rgb) => Ok(()),
            other => Err(Self::illegal_field(
                SYM_STYLE,
                referrer.entity_id,
                SYM_TEXT_COLOR,
                "text_color",
                format!(
                    "Style 'text_color' ($19) must be an Int in 0..=0x00FF_FFFF, found {:?}",
                    other
                ),
            )),
        }
    }
}
