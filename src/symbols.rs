macro_rules! define_kfx_symbols {
    ($(($id:expr, $variant:ident, $name:literal)),* $(,)?) => {
        pub static KFX_SYMBOL_TABLE: [&str; 852] = [$($name,)*];

        /// KFX symbol enum with values matching `KFX_SYMBOL_TABLE` indices.
        /// Previously generated via `scripts/gen_kfx_enum.py`; now emitted from
        /// this single `define_kfx_symbols!` table.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        #[repr(u32)]
        #[allow(non_camel_case_types)]
        pub enum KfxSymbol {
            $($variant = $id,)*
        }

        const ALL_KFX_SYMBOLS: [KfxSymbol; KFX_SYMBOL_TABLE.len()] = [
            $(KfxSymbol::$variant,)*
        ];
    };
}

define_kfx_symbols! {
    (0, KpropertyInvalid, "kProperty_Invalid"),
    (1, Ion, "$ion"),
    (2, Ion10, "$ion_1_0"),
    (3, IonSymbolTable, "$ion_symbol_table"),
    (4, Name, "name"),
    (5, Version, "version"),
    (6, Imports, "imports"),
    (7, Symbols, "symbols"),
    (8, MaxId, "max_id"),
    (9, IonSharedSymbolTable, "$ion_shared_symbol_table"),
    (10, Language, "language"),
    (11, FontFamily, "font_family"),
    (12, FontStyle, "font_style"),
    (13, FontWeight, "font_weight"),
    (14, FontVariant, "font_variant"),
    (15, FontStretch, "font_stretch"),
    (16, FontSize, "font_size"),
    (17, FontScale, "font_scale"),
    (18, OtFeatures, "ot_features"),
    (19, TextColor, "text_color"),
    (20, TextOpacity, "text_opacity"),
    (21, TextBackgroundColor, "text_background_color"),
    (22, TextBackgroundOpacity, "text_background_opacity"),
    (23, Underline, "underline"),
    (24, UnderlineColor, "underline_color"),
    (25, UnderlineOpacity, "underline_opacity"),
    (26, UnderlineWeight, "underline_weight"),
    (27, Strikethrough, "strikethrough"),
    (28, StrikethroughColor, "strikethrough_color"),
    (29, StrikethroughOpacity, "strikethrough_opacity"),
    (30, StrikethroughWeight, "strikethrough_weight"),
    (31, BaselineShift, "baseline_shift"),
    (32, Letterspacing, "letterspacing"),
    (33, Wordspacing, "wordspacing"),
    (34, TextAlignment, "text_alignment"),
    (35, TextAlignmentLast, "text_alignment_last"),
    (36, TextIndent, "text_indent"),
    (37, LeftIndent, "left_indent"),
    (38, RightIndent, "right_indent"),
    (39, SpaceBefore, "space_before"),
    (40, SpaceAfter, "space_after"),
    (41, TextTransform, "text_transform"),
    (42, LineHeight, "line_height"),
    (43, LineHeightFit, "line_height_fit"),
    (44, BaselineStyle, "baseline_style"),
    (45, Nobreak, "nobreak"),
    (46, Margin, "margin"),
    (47, MarginTop, "margin_top"),
    (48, MarginLeft, "margin_left"),
    (49, MarginBottom, "margin_bottom"),
    (50, MarginRight, "margin_right"),
    (51, Padding, "padding"),
    (52, PaddingTop, "padding_top"),
    (53, PaddingLeft, "padding_left"),
    (54, PaddingBottom, "padding_bottom"),
    (55, PaddingRight, "padding_right"),
    (56, Width, "width"),
    (57, Height, "height"),
    (58, Top, "top"),
    (59, Left, "left"),
    (60, Bottom, "bottom"),
    (61, Right, "right"),
    (62, MinHeight, "min_height"),
    (63, MinWidth, "min_width"),
    (64, MaxHeight, "max_height"),
    (65, MaxWidth, "max_width"),
    (66, FixedWidth, "fixed_width"),
    (67, FixedHeight, "fixed_height"),
    (68, Visibility, "visibility"),
    (69, Ignore, "ignore"),
    (70, FillColor, "fill_color"),
    (71, FillGradient, "fill_gradient"),
    (72, FillOpacity, "fill_opacity"),
    (73, FillBounds, "fill_bounds"),
    (74, FillRule, "fill_rule"),
    (75, StrokeColor, "stroke_color"),
    (76, StrokeWidth, "stroke_width"),
    (77, StrokeLinecap, "stroke_linecap"),
    (78, BorderOpacity, "border_opacity"),
    (79, BorderOpacityTop, "border_opacity_top"),
    (80, BorderOpacityLeft, "border_opacity_left"),
    (81, BorderOpacityBottom, "border_opacity_bottom"),
    (82, BorderOpacityRight, "border_opacity_right"),
    (83, BorderColor, "border_color"),
    (84, BorderColorTop, "border_color_top"),
    (85, BorderColorLeft, "border_color_left"),
    (86, BorderColorBottom, "border_color_bottom"),
    (87, BorderColorRight, "border_color_right"),
    (88, BorderStyle, "border_style"),
    (89, BorderStyleTop, "border_style_top"),
    (90, BorderStyleLeft, "border_style_left"),
    (91, BorderStyleBottom, "border_style_bottom"),
    (92, BorderStyleRight, "border_style_right"),
    (93, BorderWeight, "border_weight"),
    (94, BorderWeightTop, "border_weight_top"),
    (95, BorderWeightLeft, "border_weight_left"),
    (96, BorderWeightBottom, "border_weight_bottom"),
    (97, BorderWeightRight, "border_weight_right"),
    (98, Transform, "transform"),
    (99, DrawSpanningBorders, "draw_spanning_borders"),
    (100, ListStyle, "list_style"),
    (101, ListIndentStyle, "list_indent_style"),
    (102, ListIndent, "list_indent"),
    (103, ListReplacer, "list_replacer"),
    (104, ListStartOffset, "list_start_offset"),
    (105, OutlineColor, "outline_color"),
    (106, OutlineOffset, "outline_offset"),
    (107, OutlineStyle, "outline_style"),
    (108, OutlineWeight, "outline_weight"),
    (109, GradientType, "gradient_type"),
    (110, GradientStops, "gradient_stops"),
    (111, GradientStop, "gradient_stop"),
    (112, ColumnCount, "column_count"),
    (113, ColumnGap, "column_gap"),
    (114, ColumnMinWidth, "column_min_width"),
    (115, ColumnRuleStyle, "column_rule_style"),
    (116, ColumnRuleColor, "column_rule_color"),
    (117, ColumnRuleWeight, "column_rule_weight"),
    (118, ColumnSpan, "column_span"),
    (119, ColumnBalance, "column_balance"),
    (120, FootnoteLineStyle, "footnote_line_style"),
    (121, FootnoteLineColor, "footnote_line_color"),
    (122, FootnoteLineWeight, "footnote_line_weight"),
    (123, FootnoteLineLength, "footnote_line_length"),
    (124, FootnoteSpacing, "footnote_spacing"),
    (125, DropcapLines, "dropcap_lines"),
    (126, DropcapChars, "dropcap_chars"),
    (127, Hyphens, "hyphens"),
    (128, MinHyphenWordLength, "min_hyphen_word_length"),
    (129, MinCharsPerLine, "min_chars_per_line"),
    (130, KeepTogether, "keep_together"),
    (131, First, "first"),
    (132, Last, "last"),
    (133, BreakAfter, "break_after"),
    (134, BreakBefore, "break_before"),
    (135, BreakInside, "break_inside"),
    (136, MaxAutoGrow, "max_auto_grow"),
    (137, MinAutoShrink, "min_auto_shrink"),
    (138, ScaleWithImage, "scale_with_image"),
    (139, WrapRule, "wrap_rule"),
    (140, Float, "float"),
    (141, PageTemplates, "page_templates"),
    (142, StyleEvents, "style_events"),
    (143, Offset, "offset"),
    (144, Length, "length"),
    (145, Content, "content"),
    (146, ContentList, "content_list"),
    (147, KnockoutRegion, "knockout_region"),
    (148, TableColumnSpan, "table_column_span"),
    (149, TableRowSpan, "table_row_span"),
    (150, TableBorderCollapse, "table_border_collapse"),
    (151, Header, "header"),
    (152, ColumnFormat, "column_format"),
    (153, Title, "title"),
    (154, Description, "description"),
    (155, Id, "id"),
    (156, Layout, "layout"),
    (157, Style, "style"),
    (158, ParentStyle, "parent_style"),
    (159, Type, "type"),
    (160, Embed, "embed"),
    (161, Format, "format"),
    (162, Mime, "mime"),
    (163, Target, "target"),
    (164, ExternalResource, "external_resource"),
    (165, Location, "location"),
    (166, SearchPath, "search_path"),
    (167, ReferredResources, "referred_resources"),
    (168, Manifest, "manifest"),
    (169, ReadingOrders, "reading_orders"),
    (170, Sections, "sections"),
    (171, Condition, "condition"),
    (172, ConditionalStyling, "conditional_styling"),
    (173, StyleName, "style_name"),
    (174, SectionName, "section_name"),
    (175, ResourceName, "resource_name"),
    (176, StoryName, "story_name"),
    (177, GradientName, "gradient_name"),
    (178, ReadingOrderName, "reading_order_name"),
    (179, LinkTo, "link_to"),
    (180, AnchorName, "anchor_name"),
    (181, Contains, "contains"),
    (182, Locations, "locations"),
    (183, Position, "position"),
    (184, Pid, "pid"),
    (185, Eid, "eid"),
    (186, Uri, "uri"),
    (187, LinkConfirm, "link_confirm"),
    (188, LinkUseExternalApp, "link_use_external_app"),
    (189, UpImage, "up_image"),
    (190, DownImage, "down_image"),
    (191, ParagraphMark, "paragraph_mark"),
    (192, Direction, "direction"),
    (193, PrivateParentImageScale, "PRIVATE_parent_image_scale"),
    (194, PrivateViewWidth, "PRIVATE_view_width"),
    (195, PrivateViewHeight, "PRIVATE_view_height"),
    (196, PrivateIsStorylineContent, "PRIVATE_is_storyline_content"),
    (197, PrivatePaperColor, "PRIVATE_paper_color"),
    (198, PrivateInkColor, "PRIVATE_ink_color"),
    (199, SectionTitle, "section_title"),
    (200, SectionKicker, "section_kicker"),
    (201, SectionDescription, "section_description"),
    (202, SectionAuthor, "section_author"),
    (203, SectionTags, "section_tags"),
    (204, SectionDateCreated, "section_date_created"),
    (205, IsAdvertisement, "is_advertisement"),
    (206, SmoothScrolling, "smooth_scrolling"),
    (207, HideFromToc, "hide_from_toc"),
    (208, SectionLayout, "section_layout"),
    (209, HasAudio, "has_audio"),
    (210, HasVideo, "has_video"),
    (211, HasSlideshow, "has_slideshow"),
    (212, Toc, "toc"),
    (213, Scrubbers, "scrubbers"),
    (214, Thumbnails, "thumbnails"),
    (215, Orientation, "orientation"),
    (216, BindingDirection, "binding_direction"),
    (217, SupportPortrait, "support_portrait"),
    (218, SupportLandscape, "support_landscape"),
    (219, IssueDate, "issue_date"),
    (220, BindingDirectionLeft, "binding_direction_left"),
    (221, BindingDirectionRight, "binding_direction_right"),
    (222, Author, "author"),
    (223, Isbn, "ISBN"),
    (224, Asin, "ASIN"),
    (225, IsTtsEnabled, "is_TTS_enabled"),
    (226, DateCreated, "date_created"),
    (227, Isbn10, "ISBN-10"),
    (228, Isbn13, "ISBN-13"),
    (229, Mhid, "MHID"),
    (230, TargetWidedimension, "target_WideDimension"),
    (231, TargetNarrowdimension, "target_NarrowDimension"),
    (232, Publisher, "publisher"),
    (233, CoverPage, "cover_page"),
    (234, Illustrator, "illustrator"),
    (235, NavType, "nav_type"),
    (236, Landmarks, "landmarks"),
    (237, PageList, "page_list"),
    (238, LandmarkType, "landmark_type"),
    (239, NavContainerName, "nav_container_name"),
    (240, NavUnitName, "nav_unit_name"),
    (241, Representation, "representation"),
    (242, Designation, "designation"),
    (243, Enumeration, "enumeration"),
    (244, Label, "label"),
    (245, Icon, "icon"),
    (246, TargetPosition, "target_position"),
    (247, Entries, "entries"),
    (248, EntrySet, "entry_set"),
    (249, Path, "path"),
    (250, ShapeList, "shape_list"),
    (251, CdeContentType, "cde_content_type"),
    (252, ContainerList, "container_list"),
    (253, EntityDependencies, "entity_dependencies"),
    (254, MandatoryDependencies, "mandatory_dependencies"),
    (255, OptionalDependencies, "optional_dependencies"),
    (256, Amazondigitalbook, "AmazonDigitalBook"),
    (257, Inherit, "inherit"),
    (258, Metadata, "metadata"),
    (259, Storyline, "storyline"),
    (260, Section, "section"),
    (261, StyleGroup, "style_group"),
    (262, Font, "font"),
    (263, Gradient, "gradient"),
    (264, PositionMap, "position_map"),
    (265, PositionIdMap, "position_id_map"),
    (266, Anchor, "anchor"),
    (267, SectionMetadata, "section_metadata"),
    (268, HyphenDictionary, "hyphen_dictionary"),
    (269, Text, "text"),
    (270, Container, "container"),
    (271, Image, "image"),
    (272, Kvg, "kvg"),
    (273, Shape, "shape"),
    (274, Plugin, "plugin"),
    (275, Knockout, "knockout"),
    (276, List, "list"),
    (277, Listitem, "listitem"),
    (278, Table, "table"),
    (279, TableRow, "table_row"),
    (280, Sidebar, "sidebar"),
    (281, Footnote, "footnote"),
    (282, Figure, "figure"),
    (283, Inline, "inline"),
    (284, Png, "png"),
    (285, Jpg, "jpg"),
    (286, Gif, "gif"),
    (287, Pobject, "pobject"),
    (288, Localpage, "localPage"),
    (289, Hascontent, "hasContent"),
    (290, Paragraphmark, "paragraphMark"),
    (291, Or, "or"),
    (292, And, "and"),
    (293, Not, "not"),
    (294, Eq, "=="),
    (295, Neq, "!="),
    (296, Gt, ">"),
    (297, Gte, ">="),
    (298, Lt, "<"),
    (299, Lte, "<="),
    (300, Hascolor, "hasColor"),
    (301, Hasvideo, "hasVideo"),
    (302, Screenpixelwidth, "screenPixelWidth"),
    (303, Screenpixelheight, "screenPixelHeight"),
    (304, Screenactualwidth, "screenActualWidth"),
    (305, Screenactualheight, "screenActualHeight"),
    (306, Unit, "unit"),
    (307, Value, "value"),
    (308, Em, "em"),
    (309, Ex, "ex"),
    (310, Lh, "lh"),
    (311, Vw, "vw"),
    (312, Vh, "vh"),
    (313, Vmin, "vmin"),
    (314, Percent, "percent"),
    (315, Cm, "cm"),
    (316, Mm, "mm"),
    (317, In, "in"),
    (318, Pt, "pt"),
    (319, Px, "px"),
    (320, Center, "center"),
    (321, Justify, "justify"),
    (322, Horizontal, "horizontal"),
    (323, Vertical, "vertical"),
    (324, Fixed, "fixed"),
    (325, Overflow, "overflow"),
    (326, ScaleFit, "scale_fit"),
    (327, Radial, "radial"),
    (328, Solid, "solid"),
    (329, Double, "double"),
    (330, Dashed, "dashed"),
    (331, Dotted, "dotted"),
    (332, ThickThin, "thick_thin"),
    (333, ThinThick, "thin_thick"),
    (334, Groove, "groove"),
    (335, Ridge, "ridge"),
    (336, Inset, "inset"),
    (337, Outset, "outset"),
    (338, NonZero, "non_zero"),
    (339, EvenOdd, "even_odd"),
    (340, Disc, "disc"),
    (341, Square, "square"),
    (342, Circle, "circle"),
    (343, Numeric, "numeric"),
    (344, RomanLower, "roman_lower"),
    (345, RomanUpper, "roman_upper"),
    (346, AlphaLower, "alpha_lower"),
    (347, AlphaUpper, "alpha_upper"),
    (348, Null, "null"),
    (349, None, "none"),
    (350, Normal, "normal"),
    (351, Default, "default"),
    (352, Always, "always"),
    (353, Avoid, "avoid"),
    (354, Column, "column"),
    (355, Thin, "thin"),
    (356, UltraLight, "ultra_light"),
    (357, Light, "light"),
    (358, Book, "book"),
    (359, Medium, "medium"),
    (360, SemiBold, "semi_bold"),
    (361, Bold, "bold"),
    (362, UltraBold, "ultra_bold"),
    (363, Heavy, "heavy"),
    (364, UltraHeavy, "ultra_heavy"),
    (365, Condensed, "condensed"),
    (366, SemiCondensed, "semi_condensed"),
    (367, SemiExpanded, "semi_expanded"),
    (368, Expanded, "expanded"),
    (369, SmallCaps, "small_caps"),
    (370, Superscript, "superscript"),
    (371, Subscript, "subscript"),
    (372, Uppercase, "uppercase"),
    (373, Lowercase, "lowercase"),
    (374, Titlecase, "titlecase"),
    (375, Rtl, "rtl"),
    (376, Ltr, "ltr"),
    (377, ContentBounds, "content_bounds"),
    (378, BorderBounds, "border_bounds"),
    (379, PaddingBounds, "padding_bounds"),
    (380, MarginBounds, "margin_bounds"),
    (381, Oblique, "oblique"),
    (382, Italic, "italic"),
    (383, Auto, "auto"),
    (384, Manual, "manual"),
    (385, Portrait, "portrait"),
    (386, Landscape, "landscape"),
    (387, PreviewImages, "preview_images"),
    (388, OverlayResource, "overlay_resource"),
    (389, BookNavigation, "book_navigation"),
    (390, SectionNavigation, "section_navigation"),
    (391, NavContainer, "nav_container"),
    (392, NavContainers, "nav_containers"),
    (393, NavUnit, "nav_unit"),
    (394, ConditionalNavGroupUnit, "conditional_nav_group_unit"),
    (395, ResourcePath, "resource_path"),
    (396, Srl, "srl"),
    (397, Titlepage, "titlepage"),
    (398, Acknowledgements, "acknowledgements"),
    (399, Preface, "preface"),
    (400, Loi, "loi"),
    (401, Lot, "lot"),
    (402, Bibliography, "bibliography"),
    (403, Index, "index"),
    (404, Glossary, "glossary"),
    (405, Frontmatter, "frontmatter"),
    (406, Bodymatter, "bodymatter"),
    (407, Backmatter, "backmatter"),
    (408, Erl, "erl"),
    (409, Bccontid, "bcContId"),
    (410, Bccomprtype, "bcComprType"),
    (411, Bcdrmscheme, "bcDRMScheme"),
    (412, Bcchunksize, "bcChunkSize"),
    (413, Bcindextaboffset, "bcIndexTabOffset"),
    (414, Bcindextablength, "bcIndexTabLength"),
    (415, Bcdocsymboloffset, "bcDocSymbolOffset"),
    (416, Bcdocsymbollength, "bcDocSymbolLength"),
    (417, Bcrawmedia, "bcRawMedia"),
    (418, Bcrawfont, "bcRawFont"),
    (419, ContainerEntityMap, "container_entity_map"),
    (420, Pbm, "pbm"),
    (421, Both, "both"),
    (422, ResourceWidth, "resource_width"),
    (423, ResourceHeight, "resource_height"),
    (424, CoverImage, "cover_image"),
    (425, PageProgressionDirection, "page_progression_direction"),
    (426, Activate, "activate"),
    (427, Ordinal, "ordinal"),
    (428, Action, "action"),
    (429, BackdropStyle, "backdrop_style"),
    (430, Hide, "hide"),
    (431, Show, "show"),
    (432, Blank, "blank"),
    (433, OrientationLock, "orientation_lock"),
    (434, VirtualPanel, "virtual_panel"),
    (435, AutoCrop, "auto_crop"),
    (436, Selection, "selection"),
    (437, PageSpread, "page_spread"),
    (438, FacingPage, "facing_page"),
    (439, ZoomTarget, "zoom_target"),
    (440, Popup, "popup"),
    (441, Enabled, "enabled"),
    (442, Disabled, "disabled"),
    (443, ZoomPanel, "zoom_panel"),
    (444, PopupText, "popup_text"),
    (445, TextVertAnchor, "text_vert_anchor"),
    (446, TextHoriAnchor, "text_hori_anchor"),
    (447, TextTop, "text_top"),
    (448, TextBaseline, "text_baseline"),
    (449, TextBottom, "text_bottom"),
    (450, TextStart, "text_start"),
    (451, TextMiddle, "text_middle"),
    (452, TextEnd, "text_end"),
    (453, Caption, "caption"),
    (454, Body, "body"),
    (455, Footer, "footer"),
    (456, BorderSpacingVertical, "border_spacing_vertical"),
    (457, BorderSpacingHorizontal, "border_spacing_horizontal"),
    (458, HideEmptyCells, "hide_empty_cells"),
    (459, BorderRadiusTopLeft, "border_radius_top_left"),
    (460, BorderRadiusTopRight, "border_radius_top_right"),
    (461, BorderRadiusBottomLeft, "border_radius_bottom_left"),
    (462, BorderRadiusBottomRight, "border_radius_bottom_right"),
    (463, PrivateDocFonts, "PRIVATE_doc_fonts"),
    (464, VolumeLabel, "volume_label"),
    (465, ParentAsin, "parent_asin"),
    (466, AssetId, "asset_id"),
    (467, RevisionId, "revision_id"),
    (468, ZoomIn, "zoom_in"),
    (469, ZoomOut, "zoom_out"),
    (470, Btt, "btt"),
    (471, Ttb, "ttb"),
    (472, Force, "force"),
    (473, Scale, "scale"),
    (474, Source, "source"),
    (475, FitText, "fit_text"),
    (476, Clip, "clip"),
    (477, SpacingPercentBase, "spacing_percent_base"),
    (478, FitWidth, "fit_width"),
    (479, BackgroundImage, "background_image"),
    (480, BackgroundPositionx, "background_positionx"),
    (481, BackgroundPositiony, "background_positiony"),
    (482, BackgroundSizex, "background_sizex"),
    (483, BackgroundSizey, "background_sizey"),
    (484, BackgroundRepeat, "background_repeat"),
    (485, RepeatX, "repeat_x"),
    (486, RepeatY, "repeat_y"),
    (487, NoRepeat, "no_repeat"),
    (488, Relative, "relative"),
    (489, Viewport, "viewport"),
    (490, BookMetadata, "book_metadata"),
    (491, CategorisedMetadata, "categorised_metadata"),
    (492, Key, "key"),
    (493, Priority, "priority"),
    (494, Refines, "refines"),
    (495, Category, "category"),
    (496, Shadows, "shadows"),
    (497, TextShadows, "text_shadows"),
    (498, Color, "color"),
    (499, HorizontalOffset, "horizontal_offset"),
    (500, VerticalOffset, "vertical_offset"),
    (501, Blur, "blur"),
    (502, Spread, "spread"),
    (503, ListStyleImage, "list_style_image"),
    (504, CustomViewer, "custom_viewer"),
    (505, Rem, "rem"),
    (506, Ch, "ch"),
    (507, Vmax, "vmax"),
    (508, Gridlines, "gridlines"),
    (509, ParameterList, "parameter_list"),
    (510, SetParameters, "set_parameters"),
    (511, HangPunctuation, "hang_punctuation"),
    (512, Layouts, "layouts"),
    (513, LayoutName, "layout_name"),
    (514, GridSystem, "grid_system"),
    (515, ComponentLayout, "component_layout"),
    (516, Plus, "+"),
    (517, Minus, "-"),
    (518, Mul, "*"),
    (519, Div, "/"),
    (520, Assymbol, "asSymbol"),
    (521, Asstring, "asString"),
    (522, Asnumber, "asNumber"),
    (523, Aslist, "asList"),
    (524, Asstructure, "asStructure"),
    (525, Islandscape, "isLandscape"),
    (526, Isportrait, "isPortrait"),
    (527, Isfirstpage, "isFirstPage"),
    (528, TextBackgroundImage, "text_background_image"),
    (529, StrokeLinejoin, "stroke_linejoin"),
    (530, StrokeMiterlimit, "stroke_miterlimit"),
    (531, StrokeDasharray, "stroke_dasharray"),
    (532, StrokeDashoffset, "stroke_dashoffset"),
    (533, Round, "round"),
    (534, Butt, "butt"),
    (535, Miter, "miter"),
    (536, Bevel, "bevel"),
    (537, Component, "component"),
    (538, DocumentData, "document_data"),
    (539, ComponentName, "component_name"),
    (540, Salience, "salience"),
    (541, BorderRadius, "border_radius"),
    (542, ClipPathList, "clip_path_list"),
    (543, ClipPath, "clip_path"),
    (544, ClipRule, "clip_rule"),
    (545, ClipPathIndex, "clip_path_index"),
    (546, SizingBounds, "sizing_bounds"),
    (547, BackgroundOrigin, "background_origin"),
    (548, Jxr, "jxr"),
    (549, TransformOrigin, "transform_origin"),
    (550, LocationMap, "location_map"),
    (551, ListStylePosition, "list_style_position"),
    (552, Inside, "inside"),
    (553, Outside, "outside"),
    (554, Overline, "overline"),
    (555, OverlineColor, "overline_color"),
    (556, OverlineWeight, "overline_weight"),
    (557, HorizontalTb, "horizontal_tb"),
    (558, VerticalLr, "vertical_lr"),
    (559, VerticalRl, "vertical_rl"),
    (560, WritingMode, "writing_mode"),
    (561, AllSmallCaps, "all_small_caps"),
    (562, Ligatures, "ligatures"),
    (563, Kerning, "kerning"),
    (564, PageIndex, "page_index"),
    (565, Pdf, "pdf"),
    (566, TextOverflow, "text_overflow"),
    (567, Ellipsis, "ellipsis"),
    (568, TextClip, "text_clip"),
    (569, WordBreak, "word_break"),
    (570, BreakAll, "break_all"),
    (571, Kicker, "kicker"),
    (572, ArticleId, "article_id"),
    (573, All, "all"),
    (574, Browse, "browse"),
    (575, NavVisibility, "nav_visibility"),
    (576, LinkVisitedStyle, "link_visited_style"),
    (577, LinkUnvisitedStyle, "link_unvisited_style"),
    (578, NbspMode, "nbsp_mode"),
    (579, Space, "space"),
    (580, BoxAlign, "box_align"),
    (581, PanZoom, "pan_zoom"),
    (582, LetterspacingLeft, "letterspacing_left"),
    (583, GlyphTransform, "glyph_transform"),
    (584, AltText, "alt_text"),
    (585, ContentFeatures, "content_features"),
    (586, Namespace, "namespace"),
    (587, MajorVersion, "major_version"),
    (588, MinorVersion, "minor_version"),
    (589, VersionInfo, "version_info"),
    (590, Features, "features"),
    (591, Exclude, "exclude"),
    (592, Include, "include"),
    (593, FormatCapabilities, "format_capabilities"),
    (594, Bcfcapabilitiesoffset, "bcFCapabilitiesOffset"),
    (595, Bcfcapabilitieslength, "bcFCapabilitiesLength"),
    (596, HorizontalRule, "horizontal_rule"),
    (597, AuxiliaryData, "auxiliary_data"),
    (598, KfxId, "kfx_id"),
    (599, Bmp, "bmp"),
    (600, Tiff, "tiff"),
    (601, Render, "render"),
    (602, Block, "block"),
    (603, LayoutType, "layout_type"),
    (604, Model, "model"),
    (605, WordIterationType, "word_iteration_type"),
    (606, Word, "word"),
    (607, Icu, "icu"),
    (608, Structure, "structure"),
    (609, SectionPositionIdMap, "section_position_id_map"),
    (610, YjEidhashEidSectionMap, "yj.eidhash_eid_section_map"),
    (611, YjSectionPidCountMap, "yj.section_pid_count_map"),
    (612, YjBpg, "yj.bpg"),
    (613, YjAuthoring, "yj.authoring"),
    (614, YjConversion, "yj.conversion"),
    (615, YjClassification, "yj.classification"),
    (616, YjDisplay, "yj.display"),
    (617, YjNote, "yj.note"),
    (618, YjChapternote, "yj.chapternote"),
    (619, YjEndnote, "yj.endnote"),
    (620, YjSidenote, "yj.sidenote"),
    (621, YjLocationPidMap, "yj.location_pid_map"),
    (622, YjFirstLineStyle, "yj.first_line_style"),
    (623, YjNumberOfLines, "yj.number_of_lines"),
    (624, YjPercentage, "yj.percentage"),
    (625, YjFirstLineStyleType, "yj.first_line_style_type"),
    (626, YjKfxidEidMap, "yj.kfxid_eid_map"),
    (627, YjInteractiveElementList, "yj.interactive_element_list"),
    (628, YjFloatClear, "yj.float_clear"),
    (629, YjTableFeatures, "yj.table_features"),
    (630, YjTableSelectionMode, "yj.table_selection_mode"),
    (631, YjRowwise, "yj.rowwise"),
    (632, YjRegional, "yj.regional"),
    (633, YjVerticalAlign, "yj.vertical_align"),
    (634, YjSorting, "yj.sorting"),
    (635, YjVariants, "yj.variants"),
    (636, YjTiles, "yj.tiles"),
    (637, YjTileWidth, "yj.tile_width"),
    (638, YjTileHeight, "yj.tile_height"),
    (639, YjUserMarginTopPercentage, "yj.user_margin_top_percentage"),
    (640, YjUserMarginBottomPercentage, "yj.user_margin_bottom_percentage"),
    (641, YjUserMarginLeftPercentage, "yj.user_margin_left_percentage"),
    (642, YjUserMarginRightPercentage, "yj.user_margin_right_percentage"),
    (643, YjHeaderOverlay, "yj.header_overlay"),
    (644, YjFooterOverlay, "yj.footer_overlay"),
    (645, YjMaxCrop, "yj.max_crop"),
    (646, YjCollision, "yj.collision"),
    (647, YjMinAspectRatio, "yj.min_aspect_ratio"),
    (648, YjMaxAspectRatio, "yj.max_aspect_ratio"),
    (649, YjViewer, "yj.viewer"),
    (650, YjBorderPath, "yj.border_path"),
    (651, YjMajority, "yj.majority"),
    (652, YjQueue, "yj.queue"),
    (653, YjConnectedPageSpread, "yj.connected_page_spread"),
    (654, YjConnectedPanels, "yj.connected_panels"),
    (655, YjConnectedPagination, "yj.connected_pagination"),
    (656, YjEnableConnectedDps, "yj.enable_connected_dps"),
    (657, YjDisableStacking, "yj.disable_stacking"),
    (658, YjFloatAlign, "yj.float_align"),
    (659, YjSupports, "yj.supports"),
    (660, YjIllustratedLayout, "yj.illustrated_layout"),
    (661, YjDisableAdaptiveLayout, "yj.disable_adaptive_layout"),
    (662, YjDisableRepeatedHeaders, "yj.disable_repeated_headers"),
    (663, YjConditionalProperties, "yj.conditional_properties"),
    (664, YjSdlVersion, "yj.sdl_version"),
    (665, YjComicPanelViewMode, "yj.comic_panel_view_mode"),
    (666, YjGuidedView, "yj.guided_view"),
    (667, YjContentDefined, "yj.content_defined"),
    (668, YjAutoContrast, "yj.auto_contrast"),
    (669, YjBefore, "yj.before"),
    (670, YjAfter, "yj.after"),
    (671, YjAt, "yj.at"),
    (672, YjFloatBias, "yj.float_bias"),
    (673, YjFloatToBlock, "yj.float_to_block"),
    (674, BidiUnicode, "bidi_unicode"),
    (675, BidiEmbed, "bidi_embed"),
    (676, Isolate, "isolate"),
    (677, Override, "override"),
    (678, IsolateOverride, "isolate_override"),
    (679, Plaintext, "plaintext"),
    (680, Start, "start"),
    (681, End, "end"),
    (682, BidiDirection, "bidi_direction"),
    (683, Annotations, "annotations"),
    (684, PanZoomViewer, "pan_zoom_viewer"),
    (685, SelectAsGroup, "select_as_group"),
    (686, KvgContentType, "kvg_content_type"),
    (687, AnnotationType, "annotation_type"),
    (688, Math, "math"),
    (689, Mathsegment, "mathsegment"),
    (690, Mathml, "mathml"),
    (691, Nontext, "nontext"),
    (692, PathBundle, "path_bundle"),
    (693, PathList, "path_list"),
    (694, ArabicIndic, "arabic_indic"),
    (695, Persian, "persian"),
    (696, WordBoundaryList, "word_boundary_list"),
    (697, YjDictionary, "yj.dictionary"),
    (698, IsEmpty, "is_empty"),
    (699, FallbackWidth, "fallback_width"),
    (700, ImportantCells, "important_cells"),
    (701, DefaultFixedReadingOrder, "default_fixed_reading_order"),
    (702, ReadingOrderSwitchMap, "reading_order_switch_map"),
    (703, SwitchMap, "switch_map"),
    (704, TargetReadingOrder, "target_reading_order"),
    (705, SourcePosition, "source_position"),
    (706, TextOrientation, "text_orientation"),
    (707, TextCombine, "text_combine"),
    (708, CharacterWidth, "character_width"),
    (709, Fullwidth, "fullwidth"),
    (710, Halfwidth, "halfwidth"),
    (711, Quarterwidth, "quarterwidth"),
    (712, Thirdwidth, "thirdwidth"),
    (713, Proportional, "proportional"),
    (714, Yj, "yj"),
    (715, Nowrap, "nowrap"),
    (716, WhiteSpace, "white_space"),
    (717, TextEmphasisStyle, "text_emphasis_style"),
    (718, TextEmphasisColor, "text_emphasis_color"),
    (719, TextEmphasisPositionHorizontal, "text_emphasis_position_horizontal"),
    (720, TextEmphasisPositionVertical, "text_emphasis_position_vertical"),
    (721, TextEmphasisSpacing, "text_emphasis_spacing"),
    (722, TextEmphasisSize, "text_emphasis_size"),
    (723, TextEmphasisAlign, "text_emphasis_align"),
    (724, Filled, "filled"),
    (725, Open, "open"),
    (726, FilledDot, "filled_dot"),
    (727, OpenDot, "open_dot"),
    (728, FilledCircle, "filled_circle"),
    (729, OpenCircle, "open_circle"),
    (730, FilledDoubleCircle, "filled_double_circle"),
    (731, OpenDoubleCircle, "open_double_circle"),
    (732, FilledTriangle, "filled_triangle"),
    (733, OpenTriangle, "open_triangle"),
    (734, FilledSesame, "filled_sesame"),
    (735, OpenSesame, "open_sesame"),
    (736, CjkIdeographic, "cjk_ideographic"),
    (737, CjkEarthlyBranch, "cjk_earthly_branch"),
    (738, CjkHeavenlyStem, "cjk_heavenly_stem"),
    (739, Hiragana, "hiragana"),
    (740, HiraganaIroha, "hiragana_iroha"),
    (741, Katakana, "katakana"),
    (742, KatakanaIroha, "katakana_iroha"),
    (743, JapaneseFormal, "japanese_formal"),
    (744, JapaneseInformal, "japanese_informal"),
    (745, SimpChineseInformal, "simp_chinese_informal"),
    (746, SimpChineseFormal, "simp_chinese_formal"),
    (747, TradChineseInformal, "trad_chinese_informal"),
    (748, TradChineseFormal, "trad_chinese_formal"),
    (749, AltContent, "alt_content"),
    (750, YjLayoutType, "yj.layout_type"),
    (751, YjLargeTables, "yj.large_tables"),
    (752, YjInPage, "yj.in_page"),
    (753, YjTableViewer, "yj.table_viewer"),
    (754, MainContentId, "main_content_id"),
    (755, TruncatedBounds, "truncated_bounds"),
    (756, RubyContent, "ruby_content"),
    (757, RubyName, "ruby_name"),
    (758, RubyId, "ruby_id"),
    (759, RubyIdList, "ruby_id_list"),
    (760, TreatAsTitle, "treat_as_title"),
    (761, LayoutHints, "layout_hints"),
    (762, RubyPositionHorizontal, "ruby_position_horizontal"),
    (763, RubyPositionVertical, "ruby_position_vertical"),
    (764, RubyMerge, "ruby_merge"),
    (765, RubyTextAlign, "ruby_text_align"),
    (766, RubyBaseAlign, "ruby_base_align"),
    (767, RubyOverhangChars, "ruby_overhang_chars"),
    (768, RubyOverhangAmount, "ruby_overhang_amount"),
    (769, RubyTextGap, "ruby_text_gap"),
    (770, RubyBaseEdgeAlign, "ruby_base_edge_align"),
    (771, Separate, "separate"),
    (772, Collapse, "collapse"),
    (773, SpaceAround, "space_around"),
    (774, SpaceBetween, "space_between"),
    (775, Any, "any"),
    (776, Jlreq, "JLREQ"),
    (777, JisX4051, "JIS_X_4051"),
    (778, Sideways, "sideways"),
    (779, Upright, "upright"),
    (780, LineBreak, "line_break"),
    (781, Loose, "loose"),
    (782, Strict, "strict"),
    (783, Anywhere, "anywhere"),
    (784, FitTight, "fit_tight"),
    (785, KeepLinesTogether, "keep_lines_together"),
    (786, SnapBlock, "snap_block"),
    (787, RecapsReadingOrder, "recaps_reading_order"),
    (788, YjBreakAfter, "yj_break_after"),
    (789, YjBreakBefore, "yj_break_before"),
    (790, YjSemanticsHeadingLevel, "yj.semantics.heading_level"),
    (791, LowerGreek, "lower_greek"),
    (792, UpperGreek, "upper_greek"),
    (793, LowerArmenian, "lower_armenian"),
    (794, UpperArmenian, "upper_armenian"),
    (795, Georgian, "georgian"),
    (796, DecimalLeadingZero, "decimal_leading_zero"),
    (797, YjTilePadding, "yj.tile_padding"),
    (798, Headings, "headings"),
    (799, H1, "h1"),
    (800, H2, "h2"),
    (801, H3, "h3"),
    (802, H4, "h4"),
    (803, H5, "h5"),
    (804, H6, "h6"),
    (805, GradientAngle, "gradient_angle"),
    (806, GradientDirection, "gradient_direction"),
    (807, ToRight, "to_right"),
    (808, ToLeft, "to_left"),
    (809, ToTop, "to_top"),
    (810, ToBottom, "to_bottom"),
    (811, ToTopRight, "to_top_right"),
    (812, ToTopLeft, "to_top_left"),
    (813, ToBottomRight, "to_bottom_right"),
    (814, ToBottomLeft, "to_bottom_left"),
    (815, Deg, "deg"),
    (816, Grad, "grad"),
    (817, Rad, "rad"),
    (818, Turn, "turn"),
    (819, Conic, "conic"),
    (820, Linear, "linear"),
    (821, TableMetadata, "table_metadata"),
    (822, TableRowCount, "table_row_count"),
    (823, TableColumnCount, "table_column_count"),
    (824, TableCellCount, "table_cell_count"),
    (825, TableCharacterCount, "table_character_count"),
    (826, Audio, "audio"),
    (827, Video, "video"),
    (828, RenditionFlow, "rendition_flow"),
    (829, ContinueRenditionFlow, "continue_rendition_flow"),
    (830, Scrollable, "scrollable"),
    (831, Paginated, "paginated"),
    (832, StandaloneEntities, "standalone_entities"),
    (833, DocumentRegions, "document_regions"),
    (834, YjUserMarginBounds, "yj.user_margin_bounds"),
    (835, Ellipse, "ellipse"),
    (836, Rectangle, "rectangle"),
    (837, Line, "line"),
    (838, Polygon, "polygon"),
    (839, Polyline, "polyline"),
    (840, ShapeDimensions, "shape_dimensions"),
    (841, X, "x"),
    (842, Y, "y"),
    (843, Cx, "cx"),
    (844, Cy, "cy"),
    (845, RadiusX, "radius_x"),
    (846, RadiusY, "radius_y"),
    (847, StartX, "start_x"),
    (848, StartY, "start_y"),
    (849, EndX, "end_x"),
    (850, EndY, "end_y"),
    (851, VertexList, "vertex_list"),
}

pub const KFX_SYMBOL_TABLE_SIZE: usize = KFX_SYMBOL_TABLE.len();
pub const KFX_MAX_SYMBOL_ID: usize = KFX_SYMBOL_TABLE.len() - 1;

// Standard Amazon Yellowjacket (YJ / Enhanced Typesetting) Symbol Constants
pub const SYM_CONTENT: u32 = KfxSymbol::Content as u32;
pub const SYM_STYLE: u32 = KfxSymbol::Style as u32;
pub const SYM_METADATA: u32 = KfxSymbol::Metadata as u32;
pub const SYM_STORYLINE: u32 = KfxSymbol::Storyline as u32;
pub const SYM_SECTION: u32 = KfxSymbol::Section as u32;
pub const SYM_ANCHOR: u32 = KfxSymbol::Anchor as u32;
pub const SYM_CONTAINER_ENTITY_MAP: u32 = KfxSymbol::ContainerEntityMap as u32;
pub const SYM_BOOK_METADATA: u32 = KfxSymbol::BookMetadata as u32;
pub const SYM_DOCUMENT_DATA: u32 = KfxSymbol::DocumentData as u32;
pub const SYM_CONTENT_FEATURES: u32 = KfxSymbol::ContentFeatures as u32;
pub const SYM_FORMAT_CAPABILITIES: u32 = KfxSymbol::FormatCapabilities as u32;
pub const SYM_BC_FCAPABILITIES_OFFSET: u32 = KfxSymbol::Bcfcapabilitiesoffset as u32;
pub const SYM_BC_FCAPABILITIES_LENGTH: u32 = KfxSymbol::Bcfcapabilitieslength as u32;
pub const SYM_FOOTNOTE: u32 = KfxSymbol::Footnote as u32;
pub const SYM_POPUP: u32 = KfxSymbol::Popup as u32;
pub const SYM_POPUP_TEXT: u32 = KfxSymbol::PopupText as u32;
pub const SYM_AUXILIARY_DATA: u32 = KfxSymbol::AuxiliaryData as u32;
pub const SYM_SECTION_POSITION_ID_MAP: u32 = KfxSymbol::SectionPositionIdMap as u32;
pub const SYM_YJ_NOTE: u32 = KfxSymbol::YjNote as u32;
pub const SYM_YJ_LOCATION_PID_MAP: u32 = KfxSymbol::YjLocationPidMap as u32;
pub const SYM_RUBY_CONTENT: u32 = KfxSymbol::RubyContent as u32;
pub const SYM_RUBY_TEXT_ALIGN: u32 = KfxSymbol::RubyTextAlign as u32;
pub const SYM_RUBY_BASE_ALIGN: u32 = KfxSymbol::RubyBaseAlign as u32;
pub const SYM_RUBY_BASE_EDGE_ALIGN: u32 = KfxSymbol::RubyBaseEdgeAlign as u32;

/// Get the symbol name for a given symbol ID.
/// This is the preferred way to look up symbol names.
#[inline]
pub fn symbol_name(id: u64) -> Option<&'static str> {
    // Ids come from untrusted files; `as usize` would truncate on 32-bit
    // targets and alias a huge id to a valid symbol name.
    KFX_SYMBOL_TABLE.get(usize::try_from(id).ok()?).copied()
}

/// Looks up symbol ID from symbol name in O(1) time via static hash index.
pub fn symbol_id(name: &str) -> Option<u32> {
    use std::collections::HashMap;
    use std::sync::OnceLock;

    static SYMBOL_MAP: OnceLock<HashMap<&'static str, u32>> = OnceLock::new();
    let map = SYMBOL_MAP.get_or_init(|| {
        let mut m = HashMap::with_capacity(KFX_SYMBOL_TABLE.len());
        for (idx, &sym) in KFX_SYMBOL_TABLE.iter().enumerate() {
            m.insert(sym, idx as u32);
        }
        m
    });

    map.get(name).copied()
}

impl KfxSymbol {
    /// Returns the numeric Yellowjacket symbol ID (`0..=851`).
    #[inline]
    pub const fn as_u32(self) -> u32 {
        self as u32
    }

    /// Looks up the `KfxSymbol` variant for a numeric symbol ID (`0..=851`) in O(1) time.
    #[inline]
    pub const fn from_id(id: u32) -> Option<Self> {
        if (id as u64) < (ALL_KFX_SYMBOLS.len() as u64) {
            Some(ALL_KFX_SYMBOLS[id as usize])
        } else {
            None
        }
    }

    /// Returns the canonical Yellowjacket symbol string from `KFX_SYMBOL_TABLE`.
    #[inline]
    pub const fn as_str(self) -> &'static str {
        KFX_SYMBOL_TABLE[self as usize]
    }
}

impl TryFrom<u32> for KfxSymbol {
    type Error = u32;

    #[inline]
    fn try_from(id: u32) -> Result<Self, Self::Error> {
        Self::from_id(id).ok_or(id)
    }
}

use crate::ion::{IonValue, IonWriter};
use std::collections::HashMap;

pub const SINGLETON_ID: u32 = 348; // $null in KFX symbol table
pub const AMAZON_YJ_SYMBOLS_MAX_ID: u32 = 851;
pub const FIRST_LOCAL_SYMBOL_ID: u32 = AMAZON_YJ_SYMBOLS_MAX_ID + 1;

/// Dynamic local symbol manager for KFX documents.
/// Per Yellowjacket standard, shared YJ_symbols end at 851,
/// and local document symbols begin strictly at SID 852.
pub struct LocalSymbols {
    pub names: Vec<String>,
    map: HashMap<String, u32>,
}

impl LocalSymbols {
    pub fn new() -> Self {
        Self {
            names: Vec::new(),
            map: HashMap::new(),
        }
    }

    /// Retrieves an existing symbol ID in O(1) time without allocating.
    pub fn get_id(&self, name: &str) -> Option<u32> {
        self.map.get(name).copied()
    }

    /// Interns a symbol string in O(1) time, returning its local symbol ID (SID >= 852).
    pub fn intern(&mut self, name: &str) -> u32 {
        if let Some(&id) = self.map.get(name) {
            id
        } else {
            let id = FIRST_LOCAL_SYMBOL_ID + self.names.len() as u32;
            let s = name.to_string();
            self.map.insert(s.clone(), id);
            self.names.push(s);
            id
        }
    }

    pub fn to_ion_symbol_table(&self) -> Vec<u8> {
        let import_entry = IonValue::Struct(vec![
            (4, IonValue::String("YJ_symbols".to_string())), // $4 = name
            (5, IonValue::Int(10)),                          // $5 = version
            (8, IonValue::Int(AMAZON_YJ_SYMBOLS_MAX_ID as i64)), // $8 = max_id in YJ_symbols shared table
        ]);
        let sym_values: Vec<IonValue> = self.names.iter().cloned().map(IonValue::String).collect();
        let max_sid = AMAZON_YJ_SYMBOLS_MAX_ID as i64 + self.names.len() as i64;
        let symtab_struct = IonValue::Struct(vec![
            (8, IonValue::Int(max_sid)), // $8 = max_id of this document symbol table
            (6, IonValue::List(vec![import_entry])), // $6 = imports
            (7, IonValue::List(sym_values)), // $7 = symbols
        ]);

        let mut sym_writer = IonWriter::new();
        sym_writer.write_bvm();
        sym_writer.write_annotated_value(&[3], &symtab_struct); // Annotated with symbol 3 ($ion_symbol_table)
        sym_writer.into_bytes()
    }
}

impl Default for LocalSymbols {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn test_symbol_id_lookups() {
        assert_eq!(symbol_id("kProperty_Invalid"), Some(0));
        assert_eq!(symbol_id("$ion"), Some(1));
        assert_eq!(symbol_id("name"), Some(4));
        assert_eq!(symbol_id("max_id"), Some(8));
        assert_eq!(symbol_id("content_list"), Some(146));
        assert_eq!(symbol_id("position_id_map"), Some(265));
        assert_eq!(symbol_id("book_navigation"), Some(389));
        assert_eq!(symbol_id("vertex_list"), Some(851));
        assert_eq!(symbol_id("non_existent_symbol"), None);
    }

    fn canonical_variant_name(raw: &str) -> String {
        match raw {
            "ISBN-10" => "Isbn10".to_string(),
            "ISBN-13" => "Isbn13".to_string(),
            "==" => "Eq".to_string(),
            "!=" => "Neq".to_string(),
            ">" => "Gt".to_string(),
            ">=" => "Gte".to_string(),
            "<" => "Lt".to_string(),
            "<=" => "Lte".to_string(),
            "+" => "Plus".to_string(),
            "-" => "Minus".to_string(),
            "*" => "Mul".to_string(),
            "/" => "Div".to_string(),
            _ => raw
                .trim_start_matches('$')
                .split(['_', '.'])
                .filter(|part| !part.is_empty())
                .map(|part| {
                    let mut chars = part.chars();
                    let mut out = String::with_capacity(part.len());
                    if let Some(first) = chars.next() {
                        out.push(first.to_ascii_uppercase());
                    }
                    for ch in chars {
                        out.push(ch.to_ascii_lowercase());
                    }
                    out
                })
                .collect(),
        }
    }

    #[test]
    fn test_kfx_symbol_enum_full_parity_0_to_851() {
        assert_eq!(KFX_SYMBOL_TABLE.len(), 852);
        assert_eq!(KFX_SYMBOL_TABLE_SIZE, 852);
        assert_eq!(KFX_MAX_SYMBOL_ID, 851);
        assert_eq!(ALL_KFX_SYMBOLS.len(), 852);

        let mut unique_names = HashSet::with_capacity(KFX_SYMBOL_TABLE.len());
        let mut unique_variants = HashSet::with_capacity(ALL_KFX_SYMBOLS.len());

        for id in 0u32..852 {
            let table_name = KFX_SYMBOL_TABLE[id as usize];
            assert!(
                unique_names.insert(table_name),
                "Duplicate KFX_SYMBOL_TABLE entry at {}: {}",
                id,
                table_name
            );

            let sym = KfxSymbol::from_id(id).expect("valid symbol id 0..=851");
            assert_eq!(sym as u32, id);
            assert_eq!(sym.as_u32(), id);
            assert_eq!(sym.as_str(), table_name);
            assert_eq!(KfxSymbol::try_from(id), Ok(sym));
            assert_eq!(symbol_id(table_name), Some(id));
            assert_eq!(symbol_name(id as u64), Some(table_name));

            let debug_name = format!("{:?}", sym);
            assert!(
                unique_variants.insert(debug_name.clone()),
                "Duplicate KfxSymbol variant name at {}: {}",
                id,
                debug_name
            );
            assert_eq!(
                debug_name,
                canonical_variant_name(table_name),
                "Parity mismatch at SID {} ({})",
                id,
                table_name
            );
        }

        assert_eq!(unique_names.len(), 852);
        assert_eq!(unique_variants.len(), 852);
        assert_eq!(KfxSymbol::from_id(852), None);
        assert_eq!(KfxSymbol::try_from(852), Err(852));
        assert_eq!(symbol_name(852), None);
        assert_eq!(symbol_name(u64::MAX), None);

        // Verify all SYM_* constants stay aligned with KfxSymbol
        assert_eq!(SYM_CONTENT, KfxSymbol::Content as u32);
        assert_eq!(SYM_STYLE, KfxSymbol::Style as u32);
        assert_eq!(SYM_METADATA, KfxSymbol::Metadata as u32);
        assert_eq!(SYM_STORYLINE, KfxSymbol::Storyline as u32);
        assert_eq!(SYM_SECTION, KfxSymbol::Section as u32);
        assert_eq!(SYM_ANCHOR, KfxSymbol::Anchor as u32);
        assert_eq!(
            SYM_CONTAINER_ENTITY_MAP,
            KfxSymbol::ContainerEntityMap as u32
        );
        assert_eq!(SYM_BOOK_METADATA, KfxSymbol::BookMetadata as u32);
        assert_eq!(SYM_DOCUMENT_DATA, KfxSymbol::DocumentData as u32);
        assert_eq!(SYM_CONTENT_FEATURES, KfxSymbol::ContentFeatures as u32);
        assert_eq!(
            SYM_FORMAT_CAPABILITIES,
            KfxSymbol::FormatCapabilities as u32
        );
        assert_eq!(
            SYM_BC_FCAPABILITIES_OFFSET,
            KfxSymbol::Bcfcapabilitiesoffset as u32
        );
        assert_eq!(
            SYM_BC_FCAPABILITIES_LENGTH,
            KfxSymbol::Bcfcapabilitieslength as u32
        );
        assert_eq!(SYM_FOOTNOTE, KfxSymbol::Footnote as u32);
        assert_eq!(SYM_POPUP, KfxSymbol::Popup as u32);
        assert_eq!(SYM_POPUP_TEXT, KfxSymbol::PopupText as u32);
        assert_eq!(SYM_AUXILIARY_DATA, KfxSymbol::AuxiliaryData as u32);
        assert_eq!(
            SYM_SECTION_POSITION_ID_MAP,
            KfxSymbol::SectionPositionIdMap as u32
        );
        assert_eq!(SYM_YJ_NOTE, KfxSymbol::YjNote as u32);
        assert_eq!(SYM_YJ_LOCATION_PID_MAP, KfxSymbol::YjLocationPidMap as u32);
        assert_eq!(SYM_RUBY_CONTENT, KfxSymbol::RubyContent as u32);
        assert_eq!(SYM_RUBY_TEXT_ALIGN, KfxSymbol::RubyTextAlign as u32);
        assert_eq!(SYM_RUBY_BASE_ALIGN, KfxSymbol::RubyBaseAlign as u32);
        assert_eq!(
            SYM_RUBY_BASE_EDGE_ALIGN,
            KfxSymbol::RubyBaseEdgeAlign as u32
        );
    }
}
