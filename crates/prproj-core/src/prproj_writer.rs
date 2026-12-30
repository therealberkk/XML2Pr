use crate::error::Result;
use crate::ir::*;
use crate::path_map::{compute_relative_path, to_premiere_media_path};
use crate::time::{
    audio_sample_ticks, FrameRate, DEFAULT_KEYFRAME_TIME, PREMIERE_UNITY_AUDIO_GAIN,
    TICKS_PER_SECOND,
};
use crate::validator::{validate_prproj_xml, ValidationStats};
use flate2::write::GzEncoder;
use flate2::Compression;
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::Path;
use uuid::Uuid;

const BASE_TEMPLATE: &str = include_str!("../assets/base_project.xml");

const MEDIA_TYPE_VIDEO: &str = "228cda18-3625-4d2d-951e-348879e4ed93";
const MEDIA_TYPE_AUDIO: &str = "80b8e3d5-6dca-4195-aefb-cb5f407ab009";
const MEDIA_TYPE_DATA: &str = "d8143ffe-eec4-4d2a-a909-d5f7bf094dc5";
const EDITING_MODE_CUSTOM: &str = "795454d9-d3c2-429d-9474-923ab13b7018";
const SYNTHETIC_MEDIA_IMPL_ID: &str = "42008e7a-de6f-4270-96de-7e287abb9b4b";
const SYNTHETIC_BASE_TICKS: i64 = 914_457_600_000_000;
const SYNTHETIC_INFINITE_DURATION: i64 = 10_973_491_200_000_000;
const CAPTION_TEMPLATE_HASH: &str = "4ab982ab-23a1-8440-1d8a-b1b000000184";
const CAPTION_TEMPLATE_B64: &str = "bAEAAAAAAABEMyIRDAAAAAAABgAKAAQABgAAAGQAAAAAAF4AOAAQAAwAAAAAADQAMAAAAAAAAAAAACwAKwAkAAAAIAAcABgAAAAAAAAAAAAAAAAAAAAAAAAAFgAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAgAAAAAABcABwBeAAAAAAAAATAAAABQAAAAYAAAAAAAAQAAAEBBAADAQAAAQEAAAMhCAAAAASgAAAACAAAAAgAAAFD///9U////BAAGAAQAAAAAAAoACAAFAAYABwAKAAAAAAAAAAEAAAAEAAAABgAAAE1vbmFjbwAAAQAAAAwAAAAIAA4ABAAIAAgAAABsAAAAPAAAAAAANgAYAAAAFAAAAAAAAAAAABAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAwAAAAIAAQANgAAAAIAAAAQAAAAEAAAAAAAgEAAAEBC9P////j////8////BAAEAAQAAAABAAAAYQAAAA==";

pub struct EmitOptions<'a> {
    /// Target `.prproj` schema version attribute on `<Project Version="...">`.
    /// Default is `46` (Premiere Pro 2026); all future Premiere versions auto-upgrade cleanly.
    pub project_version: u32,
    /// Optional output directory used to compute `<RelativePath>` entries on `<Media>`.
    pub output_dir: Option<&'a Path>,
}

impl Default for EmitOptions<'_> {
    fn default() -> Self {
        Self {
            project_version: 46,
            output_dir: None,
        }
    }
}

pub struct EmittedProject {
    pub xml: String,
    pub gzipped: Vec<u8>,
    pub validation: ValidationStats,
}

struct MediaHandles {
    master_clip_uid: String,
    clip_project_item_uid: String,
    video_source_id: Option<u32>,
    audio_source_id: Option<u32>,
    markers_id: u32,
    audio_channels: u32,
    audio_sample_rate: u32,
    frame_rate: FrameRate,
    width: u32,
    height: u32,
}

struct SequenceHandles {
    master_clip_uid: String,
    clip_project_item_uid: String,
    video_source_id: u32,
    audio_source_id: u32,
    markers_id: u32,
    frame_rate: FrameRate,
    audio_sample_rate: u32,
    width: u32,
    height: u32,
}

struct Builder {
    next_id: u32,
    next_seq_id: u32,
    nodes: String,
}

impl Builder {
    fn new() -> Self {
        Self {
            // 1..39 are reserved by base_project.xml
            next_id: 100,
            next_seq_id: 1,
            nodes: String::with_capacity(64 * 1024),
        }
    }

    fn alloc_id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn alloc_uid(&mut self) -> String {
        Uuid::new_v4().to_string()
    }

    fn alloc_seq_id(&mut self) -> u32 {
        let id = self.next_seq_id;
        self.next_seq_id += 1;
        id
    }

    fn emit_markers(&mut self, markers: &[MarkerIr], fps: FrameRate) -> u32 {
        let markers_id = self.alloc_id();
        let mut marker_entries = String::new();
        for (idx, m) in markers.iter().enumerate() {
            let mid = self.alloc_id();
            let mguid = self.alloc_uid();
            let start_ticks = fps.frames_to_ticks(m.in_frame);
            let mut dva = serde_json::json!({
                "DVAMarker": {
                    "mComment": m.comment,
                    "mName": m.name,
                    "mStartTime": { "ticks": start_ticks },
                    "mType": "Comment"
                }
            });
            if let Some(out_f) = m.out_frame
                && out_f > m.in_frame {
                    let dur = fps.frames_to_ticks(out_f - m.in_frame);
                    dva["DVAMarker"]["mDuration"] = serde_json::json!({ "ticks": dur });
                }
            let dva_str = escape_xml(&dva.to_string());
            let _ = write!(
                self.nodes,
                "\t<Marker ObjectID=\"{mid}\" ClassID=\"a45508e0-3ff7-4d04-90a7-2e0dfff4c910\" Version=\"3\">\n\
                 \t\t<DVAMarker>{dva_str}</DVAMarker>\n\
                 \t</Marker>\n"
            );
            let _ = write!(
                marker_entries,
                "\t\t\t<Marker Version=\"1\" Index=\"{idx}\">\n\
                 \t\t\t\t<First>{mguid}</First>\n\
                 \t\t\t\t<Second ObjectRef=\"{mid}\" />\n\
                 \t\t\t</Marker>\n"
            );
        }

        if marker_entries.is_empty() {
            let _ = write!(
                self.nodes,
                "\t<Markers ObjectID=\"{markers_id}\" ClassID=\"bee50706-b524-416c-9f03-b596ce5f6866\" Version=\"4\">\n\
                 \t\t<ByGUID>byGUID</ByGUID>\n\
                 \t\t<LastMetadataState>00000000-0000-0000-0000-000000000000</LastMetadataState>\n\
                 \t\t<LastContentState>00000000-0000-0000-0000-000000000000</LastContentState>\n\
                 \t</Markers>\n"
            );
        } else {
            let _ = write!(
                self.nodes,
                "\t<Markers ObjectID=\"{markers_id}\" ClassID=\"bee50706-b524-416c-9f03-b596ce5f6866\" Version=\"4\">\n\
                 \t\t<Markers Version=\"1\">\n\
                 {marker_entries}\
                 \t\t</Markers>\n\
                 \t\t<ByGUID>byGUID</ByGUID>\n\
                 \t\t<LastMetadataState>00000000-0000-0000-0000-000000000000</LastMetadataState>\n\
                 \t\t<LastContentState>00000000-0000-0000-0000-000000000000</LastContentState>\n\
                 \t</Markers>\n"
            );
        }
        markers_id
    }

    fn emit_empty_audio_component_chain(&mut self) -> u32 {
        let id = self.alloc_id();
        let _ = write!(
            self.nodes,
            "\t<AudioComponentChain ObjectID=\"{id}\" ClassID=\"3cb131d1-d3c0-47ae-a19a-bdf75ea11674\" Version=\"4\">\n\
             \t\t<ComponentChain Version=\"3\">\n\
             \t\t</ComponentChain>\n\
             \t</AudioComponentChain>\n"
        );
        id
    }

    fn emit_empty_video_component_chain(&mut self, seq_id: u32) -> u32 {
        let id = self.alloc_id();
        let _ = write!(
            self.nodes,
            "\t<VideoComponentChain ObjectID=\"{id}\" ClassID=\"0970e08a-f58f-4108-b29a-1a717b8e12e2\" Version=\"3\">\n\
             \t\t<ComponentChain Version=\"3\">\n\
             \t\t</ComponentChain>\n\
             \t\t<SeqID>{seq_id}</SeqID>\n\
             \t</VideoComponentChain>\n"
        );
        id
    }

    fn emit_track_audio_chain(&mut self, audio_rate: i64) -> u32 {
        let vol_param = self.alloc_id();
        let mute_param = self.alloc_id();
        let fader_id = self.alloc_id();
        let meter_id = self.alloc_id();
        let chain_id = self.alloc_id();

        let _ = write!(
            self.nodes,
            "\t<AudioComponentParam ObjectID=\"{vol_param}\" ClassID=\"a714635e-a628-4b27-9d59-77eba47dbc1a\" Version=\"10\">\n\
             \t\t<Timestamp>0</Timestamp>\n\
             \t\t<RangeLocked>false</RangeLocked>\n\
             \t\t<UnitsString>dB</UnitsString>\n\
             \t\t<Name>Volume</Name>\n\
             \t\t<UpperBound>5.6234130859375</UpperBound>\n\
             \t</AudioComponentParam>\n\
             \t<AudioComponentParam ObjectID=\"{mute_param}\" ClassID=\"32657501-3aa4-445f-a49b-d09ecb9fa1ae\" Version=\"10\">\n\
             \t\t<Timestamp>0</Timestamp>\n\
             \t\t<RangeLocked>false</RangeLocked>\n\
             \t\t<Name>Mute</Name>\n\
             \t</AudioComponentParam>\n\
             \t<AudioFader ObjectID=\"{fader_id}\" ClassID=\"1a38c583-ed5c-11d5-abc4-c1cbf61ec590\" Version=\"3\">\n\
             \t\t<AudioComponent Version=\"3\">\n\
             \t\t\t<Component Version=\"7\">\n\
             \t\t\t\t<Params Version=\"1\">\n\
             \t\t\t\t\t<Param Index=\"0\" ObjectRef=\"{vol_param}\" />\n\
             \t\t\t\t\t<Param Index=\"1\" ObjectRef=\"{mute_param}\" />\n\
             \t\t\t\t</Params>\n\
             \t\t\t\t<ID>1</ID>\n\
             \t\t\t</Component>\n\
             \t\t\t<AudioChannelLayout>[{{\"channellabel\":100}},{{\"channellabel\":101}}]</AudioChannelLayout>\n\
             \t\t\t<AudioComponentType>1</AudioComponentType>\n\
             \t\t\t<FrameRate>{audio_rate}</FrameRate>\n\
             \t\t\t<ChannelType>1</ChannelType>\n\
             \t\t</AudioComponent>\n\
             \t</AudioFader>\n\
             \t<AudioMeter ObjectID=\"{meter_id}\" ClassID=\"72ea4700-f615-11d5-abc4-c186585e63e0\" Version=\"2\">\n\
             \t\t<AudioComponent Version=\"3\">\n\
             \t\t\t<Component Version=\"7\">\n\
             \t\t\t\t<ID>2</ID>\n\
             \t\t\t</Component>\n\
             \t\t\t<AudioChannelLayout>[{{\"channellabel\":100}},{{\"channellabel\":101}}]</AudioChannelLayout>\n\
             \t\t\t<AudioComponentType>2</AudioComponentType>\n\
             \t\t\t<FrameRate>{audio_rate}</FrameRate>\n\
             \t\t\t<ChannelType>1</ChannelType>\n\
             \t\t</AudioComponent>\n\
             \t</AudioMeter>\n\
             \t<AudioComponentChain ObjectID=\"{chain_id}\" ClassID=\"3cb131d1-d3c0-47ae-a19a-bdf75ea11674\" Version=\"4\">\n\
             \t\t<ComponentChain Version=\"3\">\n\
             \t\t\t<Components Version=\"1\">\n\
             \t\t\t\t<Component Index=\"0\" ObjectRef=\"{fader_id}\" />\n\
             \t\t\t\t<Component Index=\"1\" ObjectRef=\"{meter_id}\" />\n\
             \t\t\t</Components>\n\
             \t\t</ComponentChain>\n\
             \t</AudioComponentChain>\n"
        );
        chain_id
    }

    fn emit_stereo_panner(&mut self, audio_rate: i64, balance: f64) -> u32 {
        let bal_param = self.alloc_id();
        let panner_id = self.alloc_id();
        let bal = balance.clamp(0.0, 1.0);
        let _ = write!(
            self.nodes,
            "\t<AudioComponentParam ObjectID=\"{bal_param}\" ClassID=\"a714635e-a628-4b27-9d59-77eba47dbc1a\" Version=\"10\">\n\
             \t\t<StartKeyframe>{DEFAULT_KEYFRAME_TIME},{bal:.6},0,0,0,0,0,0</StartKeyframe>\n\
             \t\t<CurrentValue>{bal:.6}</CurrentValue>\n\
             \t\t<Timestamp>0</Timestamp>\n\
             \t\t<RangeLocked>false</RangeLocked>\n\
             \t\t<Name>Balance</Name>\n\
             \t</AudioComponentParam>\n\
             \t<StereoToStereoPanProcessor ObjectID=\"{panner_id}\" ClassID=\"7bf86a01-efbe-11d5-abc4-c1ce2b1e9090\" Version=\"1\">\n\
             \t\t<PanProcessor Version=\"3\">\n\
             \t\t\t<AudioComponent Version=\"3\">\n\
             \t\t\t\t<Component Version=\"7\">\n\
             \t\t\t\t\t<Params Version=\"1\">\n\
             \t\t\t\t\t\t<Param Index=\"0\" ObjectRef=\"{bal_param}\" />\n\
             \t\t\t\t\t</Params>\n\
             \t\t\t\t\t<ID>4294967280</ID>\n\
             \t\t\t\t</Component>\n\
             \t\t\t\t<AudioChannelLayout>[{{\"channellabel\":100}},{{\"channellabel\":101}}]</AudioChannelLayout>\n\
             \t\t\t\t<AudioComponentType>0</AudioComponentType>\n\
             \t\t\t\t<FrameRate>{audio_rate}</FrameRate>\n\
             \t\t\t\t<OutputAudioChannelLayout>{{\"SerializerWrappedObject\": [{{\"channellabel\": 100}}, {{\"channellabel\": 101}}]}}</OutputAudioChannelLayout>\n\
             \t\t\t\t<ChannelType>1</ChannelType>\n\
             \t\t\t</AudioComponent>\n\
             \t\t\t<OutputAudioChannelLayout>[{{\"channellabel\":100}},{{\"channellabel\":101}}]</OutputAudioChannelLayout>\n\
             \t\t\t<InputAudioChannelLayout>[{{\"channellabel\":100}},{{\"channellabel\":101}}]</InputAudioChannelLayout>\n\
             \t\t</PanProcessor>\n\
             \t</StereoToStereoPanProcessor>\n"
        );
        panner_id
    }

    fn emit_clip_audio_volume_chain(
        &mut self,
        linear_level: f64,
        level_keyframes: &[ScalarKeyframe],
        clip_fps: FrameRate,
        stereo: bool,
        audio_rate: i64,
    ) -> u32 {
        let mute_param = self.alloc_id();
        let level_param = self.alloc_id();
        let filter_id = self.alloc_id();
        let chain_id = self.alloc_id();

        let premiere_gain = (linear_level.max(0.0) * PREMIERE_UNITY_AUDIO_GAIN).min(1.0);
        let kf_tag = if level_keyframes.is_empty() {
            String::new()
        } else {
            let mut kfs = String::new();
            for kf in level_keyframes {
                let ticks = clip_fps.frames_to_ticks(kf.frame);
                let g = (kf.value.max(0.0) * PREMIERE_UNITY_AUDIO_GAIN).min(1.0);
                if kf.ease {
                    let _ = write!(
                        kfs,
                        "{ticks},{g:.12},5,0,0,0.33333333333333331,0,0.33333333333333331;"
                    );
                } else {
                    let _ = write!(
                        kfs,
                        "{ticks},{g:.12},0,0,0,0.16666666666666666,0,0.16666666666666666;"
                    );
                }
            }
            format!("\t\t<Keyframes>{kfs}</Keyframes>\n")
        };
        let (layout, ch_type, ch_cfg, match_name) = if stereo {
            (
                r#"[{"channellabel":100},{"channellabel":101}]"#,
                1,
                r#"{"in":[{"layout":[100,101],"name":"Stereo In","type":1}],"out":[{"layout":[100,101],"name":"Stereo Out","type":1}]}"#,
                "Internal Volume Stereo",
            )
        } else {
            (
                r#"[{"channellabel":0}]"#,
                0,
                r#"{"in":[{"layout":[0],"name":"Mono In","type":0}],"out":[{"layout":[0],"name":"Mono Out","type":0}]}"#,
                "Internal Volume Mono",
            )
        };

        let _ = write!(
            self.nodes,
            "\t<AudioComponentParam ObjectID=\"{mute_param}\" ClassID=\"32657501-3aa4-445f-a49b-d09ecb9fa1ae\" Version=\"10\">\n\
             \t\t<Timestamp>0</Timestamp>\n\
             \t\t<RangeLocked>false</RangeLocked>\n\
             \t\t<Name>Mute</Name>\n\
             \t</AudioComponentParam>\n\
             \t<AudioComponentParam ObjectID=\"{level_param}\" ClassID=\"a714635e-a628-4b27-9d59-77eba47dbc1a\" Version=\"10\">\n\
             \t\t<StartKeyframe>{DEFAULT_KEYFRAME_TIME},{premiere_gain:.12},0,0,0,0,0,0</StartKeyframe>\n\
             \t\t<CurrentValue>{premiere_gain:.16}</CurrentValue>\n\
             {kf_tag}\
             \t\t<Timestamp>0</Timestamp>\n\
             \t\t<RangeLocked>false</RangeLocked>\n\
             \t\t<UnitsString>dB</UnitsString>\n\
             \t\t<Name>Level</Name>\n\
             \t</AudioComponentParam>\n\
             \t<AudioFilterComponent ObjectID=\"{filter_id}\" ClassID=\"d77a90a0-6c9e-44bf-9b20-de8c21168fe1\" Version=\"4\">\n\
             \t\t<AudioComponent Version=\"3\">\n\
             \t\t\t<Component Version=\"7\">\n\
             \t\t\t\t<Params Version=\"1\">\n\
             \t\t\t\t\t<Param Index=\"0\" ObjectRef=\"{mute_param}\" />\n\
             \t\t\t\t\t<Param Index=\"1\" ObjectRef=\"{level_param}\" />\n\
             \t\t\t\t</Params>\n\
             \t\t\t\t<Intrinsic>true</Intrinsic>\n\
             \t\t\t\t<ID>1</ID>\n\
             \t\t\t</Component>\n\
             \t\t\t<AudioChannelLayout>{layout}</AudioChannelLayout>\n\
             \t\t\t<AudioComponentType>0</AudioComponentType>\n\
             \t\t\t<FrameRate>{audio_rate}</FrameRate>\n\
             \t\t\t<ChannelType>{ch_type}</ChannelType>\n\
             \t\t</AudioComponent>\n\
             \t\t<FilterPreset>0</FilterPreset>\n\
             \t\t<ChannelConfigData>{ch_cfg}</ChannelConfigData>\n\
             \t\t<FilterIndex>-1</FilterIndex>\n\
             \t\t<FilterMatchName>{match_name}</FilterMatchName>\n\
             \t</AudioFilterComponent>\n\
             \t<AudioComponentChain ObjectID=\"{chain_id}\" ClassID=\"3cb131d1-d3c0-47ae-a19a-bdf75ea11674\" Version=\"4\">\n\
             \t\t<ComponentChain Version=\"3\">\n\
             \t\t\t<Components Version=\"1\">\n\
             \t\t\t\t<Component Index=\"0\" ObjectRef=\"{filter_id}\" />\n\
             \t\t\t</Components>\n\
             \t\t</ComponentChain>\n\
             \t</AudioComponentChain>\n"
        );
        chain_id
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_clip_video_component_chain(
        &mut self,
        motion: &VideoMotionIr,
        crop: &VideoCropIr,
        blend_mode: Option<&str>,
        flip_horizontal: bool,
        flip_vertical: bool,
        opacity: f64,
        opacity_keyframes: &[ScalarKeyframe],
        clip_fps: FrameRate,
        seq_id: u32,
    ) -> u32 {
        let mut comp_refs: Vec<u32> = Vec::new();
        let mut next_comp_id = 3u32;
        let default_motion = motion.is_default();
        let (bm_p2, bm_p3) = map_premiere_blend_mode(blend_mode);

        // Intrinsic Opacity + Blend Mode filter (static or keyframed)
        let op_p0 = self.alloc_id();
        let op_p1 = self.alloc_id();
        let op_p2 = self.alloc_id();
        let op_filter = self.alloc_id();
        let op_kf_xml = format_scalar_keyframes_tags(opacity_keyframes, clip_fps);
        let _ = write!(
            self.nodes,
            "\t<VideoComponentParam ObjectID=\"{op_p0}\" ClassID=\"fe47129e-6c94-4fc0-95d5-c056a517aaf3\" Version=\"10\">\n\
             \t\t<RangeLocked>false</RangeLocked>\n\
             {op_kf_xml}\
             \t\t<StartKeyframe>{DEFAULT_KEYFRAME_TIME},{opacity:.6},0,0,0,0,0,0</StartKeyframe>\n\
             \t\t<CurrentValue>{opacity:.6}</CurrentValue>\n\
             \t\t<LowerBound>0</LowerBound>\n\
             \t\t<UpperBound>100</UpperBound>\n\
             \t\t<ParameterID>1</ParameterID>\n\
             \t\t<Name>Opacity</Name>\n\
             \t</VideoComponentParam>\n\
             \t<VideoComponentParam ObjectID=\"{op_p1}\" ClassID=\"6e02e8bb-2569-46b2-8ab1-4ab11c43e9c8\" Version=\"10\">\n\
             \t\t<DiscontinuousInterpolate>true</DiscontinuousInterpolate>\n\
             \t\t<ParameterControlType>10</ParameterControlType>\n\
             \t\t<StartKeyframe>{DEFAULT_KEYFRAME_TIME},{bm_p2},0,0,0,0,0,0</StartKeyframe>\n\
             \t\t<CurrentValue>{bm_p2}</CurrentValue>\n\
             \t\t<LowerBound>0</LowerBound>\n\
             \t\t<UpperBound>26</UpperBound>\n\
             \t\t<ParameterID>2</ParameterID>\n\
             \t\t<Name>Blend Mode</Name>\n\
             \t</VideoComponentParam>\n\
             \t<VideoComponentParam ObjectID=\"{op_p2}\" ClassID=\"6e02e8bb-2569-46b2-8ab1-4ab11c43e9c8\" Version=\"10\">\n\
             \t\t<DiscontinuousInterpolate>true</DiscontinuousInterpolate>\n\
             \t\t<StartKeyframe>{DEFAULT_KEYFRAME_TIME},{bm_p3},0,0,0,0,0,0</StartKeyframe>\n\
             \t\t<CurrentValue>{bm_p3}</CurrentValue>\n\
             \t\t<LowerBound>0</LowerBound>\n\
             \t\t<UpperBound>31</UpperBound>\n\
             \t\t<ParameterID>3</ParameterID>\n\
             \t\t<Name>Blend Mode</Name>\n\
             \t</VideoComponentParam>\n\
             \t<VideoFilterComponent ObjectID=\"{op_filter}\" ClassID=\"d10da199-beea-4dd1-b941-ed3a78766d50\" Version=\"9\">\n\
             \t\t<Component Version=\"7\">\n\
             \t\t\t<Params Version=\"1\">\n\
             \t\t\t\t<Param Index=\"0\" ObjectRef=\"{op_p0}\" />\n\
             \t\t\t\t<Param Index=\"1\" ObjectRef=\"{op_p1}\" />\n\
             \t\t\t\t<Param Index=\"2\" ObjectRef=\"{op_p2}\" />\n\
             \t\t\t</Params>\n\
             \t\t\t<Intrinsic>true</Intrinsic>\n\
             \t\t\t<ID>2</ID>\n\
             \t\t\t<DisplayName>Opacity</DisplayName>\n\
             \t\t</Component>\n\
             \t\t<VideoFilterType>2</VideoFilterType>\n\
             \t\t<MatchName>AE.ADBE Opacity</MatchName>\n\
             \t\t<SequenceID>{seq_id}</SequenceID>\n\
             \t</VideoFilterComponent>\n"
        );
        comp_refs.push(op_filter);

        // Emit explicit AE.ADBE Motion component when Motion values or keyframes are present
        if !default_motion {
            let pos_x = 0.5 + motion.center_x;
            let pos_y = 0.5 + motion.center_y;
            let anc_x = 0.5 + motion.anchor_x;
            let anc_y = 0.5 + motion.anchor_y;

            let pos_kf_xml = format_point_keyframes_tags(&motion.center_keyframes, clip_fps);
            let scale_kf_xml = format_scalar_keyframes_tags(&motion.scale_keyframes, clip_fps);
            let rot_kf_xml = format_scalar_keyframes_tags(&motion.rotation_keyframes, clip_fps);
            let anc_kf_xml = format_point_keyframes_tags(&motion.anchor_keyframes, clip_fps);

            let p_pos = self.alloc_id();
            let p_scale = self.alloc_id();
            let p_scale_w = self.alloc_id();
            let p_uniform = self.alloc_id();
            let p_rot = self.alloc_id();
            let p_anc = self.alloc_id();
            let p_af = self.alloc_id();
            let p_cl = self.alloc_id();
            let p_ct = self.alloc_id();
            let p_cr = self.alloc_id();
            let p_cb = self.alloc_id();
            let motion_filter = self.alloc_id();

            let _ = write!(
                self.nodes,
                "\t<PointComponentParam ObjectID=\"{p_pos}\" ClassID=\"ca81d347-309b-44d2-acc7-1c572efb973c\" Version=\"4\">\n\
                 \t\t<DiscontinuousInterpolate>false</DiscontinuousInterpolate>\n\
                 \t\t<IsLocked>false</IsLocked>\n\
                 {pos_kf_xml}\
                 \t\t<StartKeyframe>{DEFAULT_KEYFRAME_TIME},{pos_x:.10}:{pos_y:.10},0,0,0,0,0,0,5,4,0,0,0,0</StartKeyframe>\n\
                 \t\t<ParameterID>1</ParameterID>\n\
                 \t\t<Name>Position</Name>\n\
                 \t</PointComponentParam>\n\
                 \t<VideoComponentParam ObjectID=\"{p_scale}\" ClassID=\"fe47129e-6c94-4fc0-95d5-c056a517aaf3\" Version=\"10\">\n\
                 \t\t<RangeLocked>false</RangeLocked>\n\
                 {scale_kf_xml}\
                 \t\t<StartKeyframe>{DEFAULT_KEYFRAME_TIME},{scale:.6},0,0,0,0,0,0</StartKeyframe>\n\
                 \t\t<ParameterID>2</ParameterID>\n\
                 \t\t<Name>Scale</Name>\n\
                 \t</VideoComponentParam>\n\
                 \t<VideoComponentParam ObjectID=\"{p_scale_w}\" ClassID=\"fe47129e-6c94-4fc0-95d5-c056a517aaf3\" Version=\"10\">\n\
                 \t\t<StartKeyframe>{DEFAULT_KEYFRAME_TIME},{scale:.6},0,0,0,0,0,0</StartKeyframe>\n\
                 \t\t<ParameterID>3</ParameterID>\n\
                 \t\t<Name>Scale Width</Name>\n\
                 \t</VideoComponentParam>\n\
                 \t<VideoComponentParam ObjectID=\"{p_uniform}\" ClassID=\"cc12343e-f113-4d3b-ae05-b287db77d461\" Version=\"10\">\n\
                 \t\t<StartKeyframe>{DEFAULT_KEYFRAME_TIME},true,0,0,0,0,0,0</StartKeyframe>\n\
                 \t\t<ParameterID>4</ParameterID>\n\
                 \t\t<Name> </Name>\n\
                 \t</VideoComponentParam>\n\
                 \t<VideoComponentParam ObjectID=\"{p_rot}\" ClassID=\"fe47129e-6c94-4fc0-95d5-c056a517aaf3\" Version=\"10\">\n\
                 \t\t<RangeLocked>false</RangeLocked>\n\
                 {rot_kf_xml}\
                 \t\t<StartKeyframe>{DEFAULT_KEYFRAME_TIME},{rot:.6},0,0,0,0,0,0</StartKeyframe>\n\
                 \t\t<ParameterID>5</ParameterID>\n\
                 \t\t<Name>Rotation</Name>\n\
                 \t</VideoComponentParam>\n\
                 \t<PointComponentParam ObjectID=\"{p_anc}\" ClassID=\"ca81d347-309b-44d2-acc7-1c572efb973c\" Version=\"4\">\n\
                 \t\t<DiscontinuousInterpolate>false</DiscontinuousInterpolate>\n\
                 \t\t<IsLocked>false</IsLocked>\n\
                 {anc_kf_xml}\
                 \t\t<StartKeyframe>{DEFAULT_KEYFRAME_TIME},{anc_x:.10}:{anc_y:.10},0,0,0,0,0,0,5,4,0,0,0,0</StartKeyframe>\n\
                 \t\t<ParameterID>6</ParameterID>\n\
                 \t\t<Name>Anchor Point</Name>\n\
                 \t</PointComponentParam>\n\
                 \t<VideoComponentParam ObjectID=\"{p_af}\" ClassID=\"a4ff2d6e-7ac2-44f8-9d52-17d9ca50e542\" Version=\"10\">\n\
                 \t\t<StartKeyframe>{DEFAULT_KEYFRAME_TIME},0.,0,0,0,0,0,0</StartKeyframe>\n\
                 \t\t<ParameterID>7</ParameterID>\n\
                 \t\t<Name>Anti-flicker Filter</Name>\n\
                 \t</VideoComponentParam>\n\
                 \t<VideoComponentParam ObjectID=\"{p_cl}\" ClassID=\"fe47129e-6c94-4fc0-95d5-c056a517aaf3\" Version=\"10\">\n\
                 \t\t<StartKeyframe>{DEFAULT_KEYFRAME_TIME},0.,0,0,0,0,0,0</StartKeyframe>\n\
                 \t\t<ParameterID>8</ParameterID>\n\
                 \t\t<Name>Crop Left</Name>\n\
                 \t</VideoComponentParam>\n\
                 \t<VideoComponentParam ObjectID=\"{p_ct}\" ClassID=\"fe47129e-6c94-4fc0-95d5-c056a517aaf3\" Version=\"10\">\n\
                 \t\t<StartKeyframe>{DEFAULT_KEYFRAME_TIME},0.,0,0,0,0,0,0</StartKeyframe>\n\
                 \t\t<ParameterID>9</ParameterID>\n\
                 \t\t<Name>Crop Top</Name>\n\
                 \t</VideoComponentParam>\n\
                 \t<VideoComponentParam ObjectID=\"{p_cr}\" ClassID=\"fe47129e-6c94-4fc0-95d5-c056a517aaf3\" Version=\"10\">\n\
                 \t\t<StartKeyframe>{DEFAULT_KEYFRAME_TIME},0.,0,0,0,0,0,0</StartKeyframe>\n\
                 \t\t<ParameterID>10</ParameterID>\n\
                 \t\t<Name>Crop Right</Name>\n\
                 \t</VideoComponentParam>\n\
                 \t<VideoComponentParam ObjectID=\"{p_cb}\" ClassID=\"fe47129e-6c94-4fc0-95d5-c056a517aaf3\" Version=\"10\">\n\
                 \t\t<StartKeyframe>{DEFAULT_KEYFRAME_TIME},0.,0,0,0,0,0,0</StartKeyframe>\n\
                 \t\t<ParameterID>11</ParameterID>\n\
                 \t\t<Name>Crop Bottom</Name>\n\
                 \t</VideoComponentParam>\n\
                 \t<VideoFilterComponent ObjectID=\"{motion_filter}\" ClassID=\"d10da199-beea-4dd1-b941-ed3a78766d50\" Version=\"9\">\n\
                 \t\t<Component Version=\"7\">\n\
                 \t\t\t<Params Version=\"1\">\n\
                 \t\t\t\t<Param Index=\"0\" ObjectRef=\"{p_pos}\" />\n\
                 \t\t\t\t<Param Index=\"1\" ObjectRef=\"{p_scale}\" />\n\
                 \t\t\t\t<Param Index=\"2\" ObjectRef=\"{p_scale_w}\" />\n\
                 \t\t\t\t<Param Index=\"3\" ObjectRef=\"{p_uniform}\" />\n\
                 \t\t\t\t<Param Index=\"4\" ObjectRef=\"{p_rot}\" />\n\
                 \t\t\t\t<Param Index=\"5\" ObjectRef=\"{p_anc}\" />\n\
                 \t\t\t\t<Param Index=\"6\" ObjectRef=\"{p_af}\" />\n\
                 \t\t\t\t<Param Index=\"7\" ObjectRef=\"{p_cl}\" />\n\
                 \t\t\t\t<Param Index=\"8\" ObjectRef=\"{p_ct}\" />\n\
                 \t\t\t\t<Param Index=\"9\" ObjectRef=\"{p_cr}\" />\n\
                 \t\t\t\t<Param Index=\"10\" ObjectRef=\"{p_cb}\" />\n\
                 \t\t\t</Params>\n\
                 \t\t\t<Intrinsic>true</Intrinsic>\n\
                 \t\t\t<ID>1</ID>\n\
                 \t\t\t<DisplayName>Motion</DisplayName>\n\
                 \t\t</Component>\n\
                 \t\t<VideoFilterType>2</VideoFilterType>\n\
                 \t\t<MatchName>AE.ADBE Motion</MatchName>\n\
                 \t\t<SequenceID>{seq_id}</SequenceID>\n\
                 \t</VideoFilterComponent>\n",
                scale = motion.scale,
                rot = motion.rotation,
            );
            comp_refs.push(motion_filter);
        }

        // Emit AE.ADBE AECrop when crop values are non-zero
        if !crop.is_default() {
            let cid = next_comp_id;
            next_comp_id += 1;
            let p_l = self.alloc_id();
            let p_t = self.alloc_id();
            let p_r = self.alloc_id();
            let p_b = self.alloc_id();
            let p_z = self.alloc_id();
            let p_f = self.alloc_id();
            let crop_filter = self.alloc_id();
            let _ = write!(
                self.nodes,
                "\t<VideoComponentParam ObjectID=\"{p_l}\" ClassID=\"fe47129e-6c94-4fc0-95d5-c056a517aaf3\" Version=\"10\">\n\
                 \t\t<RangeLocked>false</RangeLocked>\n\
                 \t\t<Name>Left</Name>\n\
                 \t\t<ParameterID>1</ParameterID>\n\
                 \t\t<StartKeyframe>{DEFAULT_KEYFRAME_TIME},{cl:.6},0,0,0,0,0,0</StartKeyframe>\n\
                 \t\t<CurrentValue>{cl:.6}</CurrentValue>\n\
                 \t\t<LowerBound>0</LowerBound>\n\
                 \t\t<UpperBound>100</UpperBound>\n\
                 \t</VideoComponentParam>\n\
                 \t<VideoComponentParam ObjectID=\"{p_t}\" ClassID=\"fe47129e-6c94-4fc0-95d5-c056a517aaf3\" Version=\"10\">\n\
                 \t\t<RangeLocked>false</RangeLocked>\n\
                 \t\t<Name>Top</Name>\n\
                 \t\t<ParameterID>2</ParameterID>\n\
                 \t\t<StartKeyframe>{DEFAULT_KEYFRAME_TIME},{ct:.6},0,0,0,0,0,0</StartKeyframe>\n\
                 \t\t<CurrentValue>{ct:.6}</CurrentValue>\n\
                 \t\t<LowerBound>0</LowerBound>\n\
                 \t\t<UpperBound>100</UpperBound>\n\
                 \t</VideoComponentParam>\n\
                 \t<VideoComponentParam ObjectID=\"{p_r}\" ClassID=\"fe47129e-6c94-4fc0-95d5-c056a517aaf3\" Version=\"10\">\n\
                 \t\t<RangeLocked>false</RangeLocked>\n\
                 \t\t<Name>Right</Name>\n\
                 \t\t<ParameterID>3</ParameterID>\n\
                 \t\t<StartKeyframe>{DEFAULT_KEYFRAME_TIME},{cr:.6},0,0,0,0,0,0</StartKeyframe>\n\
                 \t\t<CurrentValue>{cr:.6}</CurrentValue>\n\
                 \t\t<LowerBound>0</LowerBound>\n\
                 \t\t<UpperBound>100</UpperBound>\n\
                 \t</VideoComponentParam>\n\
                 \t<VideoComponentParam ObjectID=\"{p_b}\" ClassID=\"fe47129e-6c94-4fc0-95d5-c056a517aaf3\" Version=\"10\">\n\
                 \t\t<RangeLocked>false</RangeLocked>\n\
                 \t\t<Name>Bottom</Name>\n\
                 \t\t<ParameterID>4</ParameterID>\n\
                 \t\t<StartKeyframe>{DEFAULT_KEYFRAME_TIME},{cb:.6},0,0,0,0,0,0</StartKeyframe>\n\
                 \t\t<CurrentValue>{cb:.6}</CurrentValue>\n\
                 \t\t<LowerBound>0</LowerBound>\n\
                 \t\t<UpperBound>100</UpperBound>\n\
                 \t</VideoComponentParam>\n\
                 \t<VideoComponentParam ObjectID=\"{p_z}\" ClassID=\"cc12343e-f113-4d3b-ae05-b287db77d461\" Version=\"10\">\n\
                 \t\t<RangeLocked>false</RangeLocked>\n\
                 \t\t<Name> </Name>\n\
                 \t\t<ParameterID>5</ParameterID>\n\
                 \t\t<StartKeyframe>{DEFAULT_KEYFRAME_TIME},false,0,0,0,0,0,0</StartKeyframe>\n\
                 \t</VideoComponentParam>\n\
                 \t<VideoComponentParam ObjectID=\"{p_f}\" ClassID=\"6e02e8bb-2569-46b2-8ab1-4ab11c43e9c8\" Version=\"10\">\n\
                 \t\t<UpperUIBound>100</UpperUIBound>\n\
                 \t\t<LowerUIBound>-100</LowerUIBound>\n\
                 \t\t<ParameterControlType>1</ParameterControlType>\n\
                 \t\t<Name>Edge Feather</Name>\n\
                 \t\t<ParameterID>6</ParameterID>\n\
                 \t\t<StartKeyframe>{DEFAULT_KEYFRAME_TIME},0,0,0,0,0,0,0</StartKeyframe>\n\
                 \t\t<LowerBound>-30000</LowerBound>\n\
                 \t\t<UpperBound>30000</UpperBound>\n\
                 \t</VideoComponentParam>\n\
                 \t<VideoFilterComponent ObjectID=\"{crop_filter}\" ClassID=\"d10da199-beea-4dd1-b941-ed3a78766d50\" Version=\"9\">\n\
                 \t\t<Component Version=\"7\">\n\
                 \t\t\t<Params Version=\"1\">\n\
                 \t\t\t\t<Param Index=\"0\" ObjectRef=\"{p_l}\" />\n\
                 \t\t\t\t<Param Index=\"1\" ObjectRef=\"{p_t}\" />\n\
                 \t\t\t\t<Param Index=\"2\" ObjectRef=\"{p_r}\" />\n\
                 \t\t\t\t<Param Index=\"3\" ObjectRef=\"{p_b}\" />\n\
                 \t\t\t\t<Param Index=\"4\" ObjectRef=\"{p_z}\" />\n\
                 \t\t\t\t<Param Index=\"5\" ObjectRef=\"{p_f}\" />\n\
                 \t\t\t</Params>\n\
                 \t\t\t<ID>{cid}</ID>\n\
                 \t\t\t<DisplayName>Crop</DisplayName>\n\
                 \t\t</Component>\n\
                 \t\t<VideoFilterType>2</VideoFilterType>\n\
                 \t\t<MatchName>AE.ADBE AECrop</MatchName>\n\
                 \t\t<SequenceID>{seq_id}</SequenceID>\n\
                 \t</VideoFilterComponent>\n",
                cl = crop.left,
                ct = crop.top,
                cr = crop.right,
                cb = crop.bottom,
            );
            comp_refs.push(crop_filter);
        }

        if flip_horizontal {
            let cid = next_comp_id;
            next_comp_id += 1;
            let hf_id = self.alloc_id();
            let _ = write!(
                self.nodes,
                "\t<VideoFilterComponent ObjectID=\"{hf_id}\" ClassID=\"d10da199-beea-4dd1-b941-ed3a78766d50\" Version=\"9\">\n\
                 \t\t<Component Version=\"7\">\n\
                 \t\t\t<ID>{cid}</ID>\n\
                 \t\t\t<DisplayName>Horizontal Flip</DisplayName>\n\
                 \t\t</Component>\n\
                 \t\t<VideoFilterType>2</VideoFilterType>\n\
                 \t\t<MatchName>AE.ADBE Horizontal Flip</MatchName>\n\
                 \t\t<SequenceID>{seq_id}</SequenceID>\n\
                 \t</VideoFilterComponent>\n"
            );
            comp_refs.push(hf_id);
        }

        if flip_vertical {
            let cid = next_comp_id;
            let vf_id = self.alloc_id();
            let _ = write!(
                self.nodes,
                "\t<VideoFilterComponent ObjectID=\"{vf_id}\" ClassID=\"d10da199-beea-4dd1-b941-ed3a78766d50\" Version=\"9\">\n\
                 \t\t<Component Version=\"7\">\n\
                 \t\t\t<ID>{cid}</ID>\n\
                 \t\t\t<DisplayName>Vertical Flip</DisplayName>\n\
                 \t\t</Component>\n\
                 \t\t<VideoFilterType>2</VideoFilterType>\n\
                 \t\t<MatchName>AE.ADBE Vertical Flip</MatchName>\n\
                 \t\t<SequenceID>{seq_id}</SequenceID>\n\
                 \t</VideoFilterComponent>\n"
            );
            comp_refs.push(vf_id);
        }

        let chain_id = self.alloc_id();
        let mut comp_xml = String::new();
        for (i, r) in comp_refs.iter().enumerate() {
            let _ = writeln!(comp_xml, "\t\t\t\t<Component Index=\"{i}\" ObjectRef=\"{r}\" />");
        }
        let default_motion_tags = if default_motion {
            "\t\t<DefaultMotion>true</DefaultMotion>\n\t\t<DefaultMotionComponentID>1</DefaultMotionComponentID>\n"
        } else {
            "\t\t<DefaultMotion>false</DefaultMotion>\n"
        };

        let _ = write!(
            self.nodes,
            "\t<VideoComponentChain ObjectID=\"{chain_id}\" ClassID=\"0970e08a-f58f-4108-b29a-1a717b8e12e2\" Version=\"3\">\n\
             {default_motion_tags}\
             \t\t<ComponentChain Version=\"3\">\n\
             \t\t\t<Components Version=\"1\">\n\
             {comp_xml}\
             \t\t\t</Components>\n\
             \t\t</ComponentChain>\n\
             \t\t<SeqID>{seq_id}</SeqID>\n\
             \t</VideoComponentChain>\n"
        );
        chain_id
    }

    fn emit_media_asset(
        &mut self,
        asset: &MediaAsset,
        output_dir: Option<&Path>,
        grid_order: usize,
    ) -> MediaHandles {
        let media_uid = self.alloc_uid();
        let file_key = self.alloc_uid();
        let master_clip_uid = self.alloc_uid();
        let clip_project_item_uid = self.alloc_uid();

        let duration_ticks = asset.frame_rate.frames_to_ticks(asset.duration_frames.max(1));
        let frame_rate_ticks = asset.frame_rate.ticks_per_frame();
        let audio_rate_ticks = audio_sample_ticks(asset.audio_sample_rate);

        let video_stream_id = if asset.has_video {
            let vs_id = self.alloc_id();
            let _ = write!(
                self.nodes,
                "\t<VideoStream ObjectID=\"{vs_id}\" ClassID=\"a36e4719-3ec6-4a0c-ab11-8b4aab377aa5\" Version=\"24\">\n\
                 \t\t<Duration>{duration_ticks}</Duration>\n\
                 \t\t<IgnoreAlpha>true</IgnoreAlpha>\n\
                 \t\t<OriginalColorSpace>{{\"baseColorProfile\":{{\"colorProfileName\":\"BT.709,32f,Display-Referred\"}},\"baseProfileType\":1}}</OriginalColorSpace>\n\
                 \t\t<FieldTypeIsUncertain>true</FieldTypeIsUncertain>\n\
                 \t\t<IsOverridenImageOrientationType>true</IsOverridenImageOrientationType>\n\
                 \t\t<OriginalImageOrientationType>1</OriginalImageOrientationType>\n\
                 \t\t<FrameRate>{frame_rate_ticks}</FrameRate>\n\
                 \t\t<FrameRect>0,0,{w},{h}</FrameRect>\n\
                 \t\t<AlphaType>3</AlphaType>\n\
                 \t</VideoStream>\n",
                w = asset.width,
                h = asset.height
            );
            Some(vs_id)
        } else {
            None
        };

        let audio_layout_json = audio_channel_layout_json(asset.audio_channels);
        let audio_stream_id = if asset.has_audio {
            let as_id = self.alloc_id();
            let _ = write!(
                self.nodes,
                "\t<AudioStream ObjectID=\"{as_id}\" ClassID=\"0b5cf52f-2b85-4863-890b-8844b64ecfe9\" Version=\"8\">\n\
                 \t\t<AudioChannelLayout>{audio_layout_json}</AudioChannelLayout>\n\
                 \t\t<Duration>{duration_ticks}</Duration>\n\
                 \t\t<SampleType>7</SampleType>\n\
                 \t\t<FrameRate>{audio_rate_ticks}</FrameRate>\n\
                 \t</AudioStream>\n"
            );
            Some(as_id)
        } else {
            None
        };

        let premiere_path = escape_xml(&to_premiere_media_path(&asset.file_path));
        let title = escape_xml(&asset.name);
        let rel_path_tag = compute_relative_path(output_dir, &asset.file_path)
            .map(|rp| format!("\t\t<RelativePath>{}</RelativePath>\n", escape_xml(&rp)))
            .unwrap_or_default();

        let audio_stream_ref = audio_stream_id
            .map(|id| format!("\t\t<AudioStream ObjectRef=\"{id}\" />\n"))
            .unwrap_or_default();
        let video_stream_ref = video_stream_id
            .map(|id| format!("\t\t<VideoStream ObjectRef=\"{id}\" />\n"))
            .unwrap_or_default();
        let conformed_tag = if asset.has_audio {
            format!("\t\t<ConformedAudioRate>{audio_rate_ticks}</ConformedAudioRate>\n")
        } else {
            String::new()
        };

        let _ = write!(
            self.nodes,
            "\t<Media ObjectUID=\"{media_uid}\" ClassID=\"7a5c103e-f3ac-4391-b6b4-7cc3d2f9a7ff\" Version=\"31\">\n\
             {audio_stream_ref}{video_stream_ref}{rel_path_tag}\
             \t\t<ImplementationID>1fa18bfa-255c-44b1-ad73-56bcd99fceaf</ImplementationID>\n\
             \t\t<Title>{title}</Title>\n\
             \t\t<FileKey>{file_key}</FileKey>\n\
             {conformed_tag}\
             \t\t<ActualMediaFilePath>{premiere_path}</ActualMediaFilePath>\n\
             \t\t<FilePath>{premiere_path}</FilePath>\n\
             \t</Media>\n"
        );

        let video_source_id = if asset.has_video {
            let id = self.alloc_id();
            let _ = write!(
                self.nodes,
                "\t<VideoMediaSource ObjectID=\"{id}\" ClassID=\"e64ddf74-8fac-4682-8aa8-0e0ca2248949\" Version=\"2\">\n\
                 \t\t<MediaSource Version=\"4\">\n\
                 \t\t\t<Content Version=\"10\">\n\
                 \t\t\t\t<ProxyEnabled>false</ProxyEnabled>\n\
                 \t\t\t</Content>\n\
                 \t\t\t<Media ObjectURef=\"{media_uid}\" />\n\
                 \t\t</MediaSource>\n\
                 \t\t<OriginalDuration>{duration_ticks}</OriginalDuration>\n\
                 \t</VideoMediaSource>\n"
            );
            Some(id)
        } else {
            None
        };

        let audio_source_id = if asset.has_audio {
            let id = self.alloc_id();
            let _ = write!(
                self.nodes,
                "\t<AudioMediaSource ObjectID=\"{id}\" ClassID=\"f588da05-fc2a-4fbc-9383-74d653b379e3\" Version=\"2\">\n\
                 \t\t<MediaSource Version=\"4\">\n\
                 \t\t\t<Content Version=\"10\">\n\
                 \t\t\t\t<ProxyEnabled>false</ProxyEnabled>\n\
                 \t\t\t</Content>\n\
                 \t\t\t<Media ObjectURef=\"{media_uid}\" />\n\
                 \t\t</MediaSource>\n\
                 \t\t<OriginalDuration>{duration_ticks}</OriginalDuration>\n\
                 \t</AudioMediaSource>\n"
            );
            Some(id)
        } else {
            None
        };

        let markers_id = self.emit_markers(&[], asset.frame_rate);
        let logging_id = self.alloc_id();
        let tc_fmt = asset.frame_rate.video_display_format(asset.drop_frame);
        let _ = write!(
            self.nodes,
            "\t<ClipLoggingInfo ObjectID=\"{logging_id}\" ClassID=\"77ab7fdd-dcdf-465d-9906-7a330ca1e738\" Version=\"10\">\n\
             \t\t<TimecodeFormat>{tc_fmt}</TimecodeFormat>\n\
             \t\t<MediaOutPoint>{duration_ticks}</MediaOutPoint>\n\
             \t\t<ClipName>{title}</ClipName>\n\
             \t\t<MediaFrameRate>{frame_rate_ticks}</MediaFrameRate>\n\
             \t\t<MediaInPoint>0</MediaInPoint>\n\
             \t</ClipLoggingInfo>\n"
        );

        let mut master_clips: Vec<u32> = Vec::new();
        let mut audio_chains: Vec<u32> = Vec::new();

        if let Some(vs_id) = video_source_id {
            let vc_id = self.alloc_id();
            let clip_guid = self.alloc_uid();
            let _ = write!(
                self.nodes,
                "\t<VideoClip ObjectID=\"{vc_id}\" ClassID=\"9308dbef-2440-4acb-9ab2-953b9a4e82ec\" Version=\"11\">\n\
                 \t\t<Clip Version=\"19\">\n\
                 \t\t\t<MarkerOwner Version=\"1\">\n\
                 \t\t\t\t<Markers ObjectRef=\"{markers_id}\" />\n\
                 \t\t\t</MarkerOwner>\n\
                 \t\t\t<Source ObjectRef=\"{vs_id}\" />\n\
                 \t\t\t<ClipID>{clip_guid}</ClipID>\n\
                 \t\t\t<FrameRate>{frame_rate_ticks}</FrameRate>\n\
                 \t\t</Clip>\n\
                 \t\t<PosterFrame>0</PosterFrame>\n\
                 \t</VideoClip>\n"
            );
            master_clips.push(vc_id);
        }

        let mut ch_group_id: Option<u32> = None;
        if let Some(as_id) = audio_source_id {
            let ch_count = asset.audio_channels.max(1);
            let mut sec_refs = String::new();
            for ch in 0..ch_count {
                let sec_id = self.alloc_id();
                let _ = write!(
                    self.nodes,
                    "\t<SecondaryContent ObjectID=\"{sec_id}\" ClassID=\"f9d004b5-cb04-4e2f-af6f-64fadc2c4be9\" Version=\"1\">\n\
                     \t\t<Content ObjectRef=\"{as_id}\" />\n\
                     \t\t<ChannelIndex>{ch}</ChannelIndex>\n\
                     \t</SecondaryContent>\n"
                );
                let _ = writeln!(
                    sec_refs,
                    "\t\t\t<SecondaryContentItem Index=\"{ch}\" ObjectRef=\"{sec_id}\" />"
                );
            }
            let ac_id = self.alloc_id();
            let clip_guid = self.alloc_uid();
            let _ = write!(
                self.nodes,
                "\t<AudioClip ObjectID=\"{ac_id}\" ClassID=\"b8830d03-de02-41ee-84ec-fe566dc70cd9\" Version=\"8\">\n\
                 \t\t<Clip Version=\"19\">\n\
                 \t\t\t<MarkerOwner Version=\"1\">\n\
                 \t\t\t\t<Markers ObjectRef=\"{markers_id}\" />\n\
                 \t\t\t</MarkerOwner>\n\
                 \t\t\t<Source ObjectRef=\"{as_id}\" />\n\
                 \t\t\t<ClipID>{clip_guid}</ClipID>\n\
                 \t\t\t<FrameRate>{audio_rate_ticks}</FrameRate>\n\
                 \t\t</Clip>\n\
                 \t\t<SecondaryContents Version=\"1\">\n\
                 {sec_refs}\
                 \t\t</SecondaryContents>\n\
                 \t\t<AudioChannelLayout>{audio_layout_json}</AudioChannelLayout>\n\
                 \t</AudioClip>\n"
            );
            master_clips.push(ac_id);

            // Channel groups serializer
            audio_chains.push(self.emit_empty_audio_component_chain());
            let mut ch_items = String::new();
            for ch in 0..ch_count {
                let ccs_id = self.alloc_id();
                let _ = write!(
                    self.nodes,
                    "\t<ClipChannelSerializer ObjectID=\"{ccs_id}\" ClassID=\"5c89aa7a-89a6-4483-becd-f2b1def42316\" Version=\"1\">\n\
                     \t\t<SourceClipIndex>0</SourceClipIndex>\n\
                     \t\t<mSourceChannelIndex>{ch}</mSourceChannelIndex>\n\
                     \t</ClipChannelSerializer>\n"
                );
                let _ = writeln!(
                    ch_items,
                    "\t\t\t<ClipChannelItem Index=\"{ch}\" ObjectRef=\"{ccs_id}\" />"
                );
            }
            let ccvs_id = self.alloc_id();
            let ch_type = if ch_count >= 2 { 1 } else { 0 };
            let _ = write!(
                self.nodes,
                "\t<ClipChannelVectorSerializer ObjectID=\"{ccvs_id}\" ClassID=\"333d203b-3a53-4195-8894-fc7523ff3dc7\" Version=\"1\">\n\
                 \t\t<ClipChannels Version=\"1\">\n\
                 {ch_items}\
                 \t\t</ClipChannels>\n\
                 \t\t<ChannelType>{ch_type}</ChannelType>\n\
                 \t</ClipChannelVectorSerializer>\n"
            );
            let ccgvs_id = self.alloc_id();
            let _ = write!(
                self.nodes,
                "\t<ClipChannelGroupVectorSerializer ObjectID=\"{ccgvs_id}\" ClassID=\"a3127a8c-95d4-456e-a7f5-171b3f922426\" Version=\"1\">\n\
                 \t\t<ClipChannelVectors Version=\"1\">\n\
                 \t\t\t<ClipChannelVectorItem Index=\"0\" ObjectRef=\"{ccvs_id}\" />\n\
                 \t\t</ClipChannelVectors>\n\
                 \t</ClipChannelGroupVectorSerializer>\n"
            );
            ch_group_id = Some(ccgvs_id);
        }

        let mut clips_xml = String::new();
        for (idx, cid) in master_clips.iter().enumerate() {
            let _ = writeln!(clips_xml, "\t\t\t<Clip Index=\"{idx}\" ObjectRef=\"{cid}\" />");
        }
        let audio_chains_xml = if audio_chains.is_empty() {
            String::new()
        } else {
            let mut inner = String::new();
            for (idx, cid) in audio_chains.iter().enumerate() {
                let _ = writeln!(
                    inner,
                    "\t\t\t<AudioComponentChain Index=\"{idx}\" ObjectRef=\"{cid}\" />"
                );
            }
            format!("\t\t<AudioComponentChains Version=\"1\">\n{inner}\t\t</AudioComponentChains>\n")
        };
        let ch_group_tag = ch_group_id
            .map(|id| format!("\t\t<AudioClipChannelGroups ObjectRef=\"{id}\" />\n"))
            .unwrap_or_default();

        let _ = write!(
            self.nodes,
            "\t<MasterClip ObjectUID=\"{master_clip_uid}\" ClassID=\"fb11c33a-b0a9-4465-aa94-b6d5db2628cf\" Version=\"12\">\n\
             \t\t<LoggingInfo ObjectRef=\"{logging_id}\" />\n\
             {audio_chains_xml}\
             \t\t<Clips Version=\"1\">\n\
             {clips_xml}\
             \t\t</Clips>\n\
             {ch_group_tag}\
             \t\t<Name>{title}</Name>\n\
             \t\t<MasterClipChangeVersion>1</MasterClipChangeVersion>\n\
             \t</MasterClip>\n"
        );

        let label = if asset.has_video {
            "BE.Prefs.LabelColors.1"
        } else {
            "BE.Prefs.LabelColors.3"
        };
        let _ = write!(
            self.nodes,
            "\t<ClipProjectItem ObjectUID=\"{clip_project_item_uid}\" ClassID=\"cb4e0ed7-aca1-4171-8525-e3658dec06dd\" Version=\"1\">\n\
             \t\t<ProjectItem Version=\"1\">\n\
             \t\t\t<Node Version=\"1\">\n\
             \t\t\t\t<Properties Version=\"1\">\n\
             \t\t\t\t\t<project.icon.view.grid.order>{grid_order}</project.icon.view.grid.order>\n\
             \t\t\t\t\t<Column.PropertyText.Label>{label}</Column.PropertyText.Label>\n\
             \t\t\t\t</Properties>\n\
             \t\t\t</Node>\n\
             \t\t\t<Name>{title}</Name>\n\
             \t\t</ProjectItem>\n\
             \t\t<MasterClip ObjectURef=\"{master_clip_uid}\" />\n\
             \t</ClipProjectItem>\n"
        );

        MediaHandles {
            master_clip_uid,
            clip_project_item_uid,
            video_source_id,
            audio_source_id,
            markers_id,
            audio_channels: asset.audio_channels,
            audio_sample_rate: asset.audio_sample_rate,
            frame_rate: asset.frame_rate,
            width: asset.width,
            height: asset.height,
        }
    }

    fn emit_adjustment_layer_asset(
        &mut self,
        fps: FrameRate,
        width: u32,
        height: u32,
        grid_order: usize,
    ) -> MediaHandles {
        let media_uid = self.alloc_uid();
        let master_clip_uid = self.alloc_uid();
        let clip_project_item_uid = self.alloc_uid();
        let vs_id = self.alloc_id();
        let vms_id = self.alloc_id();
        let markers_id = self.emit_markers(&[], fps);
        let log_id = self.alloc_id();
        let vc_id = self.alloc_id();
        let vc_guid = self.alloc_uid();
        let ccgvs_id = self.alloc_id();

        let frame_rate_ticks = fps.ticks_per_frame();
        let tc_fmt = fps.video_display_format(false);
        let default_out = fps.frames_to_ticks(fps.timebase as i64 * 5);

        let _ = write!(
            self.nodes,
            "\t<VideoStream ObjectID=\"{vs_id}\" ClassID=\"a36e4719-3ec6-4a0c-ab11-8b4aab377aa5\" Version=\"24\">\n\
             \t\t<Duration>{SYNTHETIC_INFINITE_DURATION}</Duration>\n\
             \t\t<CodecType>1431194446</CodecType>\n\
             \t\t<IsContinuousTime>true</IsContinuousTime>\n\
             \t\t<OriginalColorSpace>{{\"baseColorProfile\":{{\"colorProfileName\":\"BT.709 RGB Full\"}},\"baseProfileType\":1}}</OriginalColorSpace>\n\
             \t\t<FieldTypeIsUncertain>true</FieldTypeIsUncertain>\n\
             \t\t<FrameRate>{frame_rate_ticks}</FrameRate>\n\
             \t\t<FrameRect>0,0,{width},{height}</FrameRect>\n\
             \t\t<IsStill>true</IsStill>\n\
             \t</VideoStream>\n\
             \t<Media ObjectUID=\"{media_uid}\" ClassID=\"7a5c103e-f3ac-4391-b6b4-7cc3d2f9a7ff\" Version=\"31\">\n\
             \t\t<VideoStream ObjectRef=\"{vs_id}\" />\n\
             \t\t<ImplementationID>{SYNTHETIC_MEDIA_IMPL_ID}</ImplementationID>\n\
             \t\t<Title>Black Video</Title>\n\
             \t\t<ActualMediaFilePath>1112293707</ActualMediaFilePath>\n\
             \t\t<FilePath>1112293707</FilePath>\n\
             \t\t<Infinite>true</Infinite>\n\
             \t</Media>\n\
             \t<VideoMediaSource ObjectID=\"{vms_id}\" ClassID=\"e64ddf74-8fac-4682-8aa8-0e0ca2248949\" Version=\"2\">\n\
             \t\t<MediaSource Version=\"4\">\n\
             \t\t\t<Content Version=\"10\">\n\
             \t\t\t</Content>\n\
             \t\t\t<Media ObjectURef=\"{media_uid}\" />\n\
             \t\t</MediaSource>\n\
             \t\t<OriginalDuration>{SYNTHETIC_INFINITE_DURATION}</OriginalDuration>\n\
             \t</VideoMediaSource>\n\
             \t<ClipLoggingInfo ObjectID=\"{log_id}\" ClassID=\"77ab7fdd-dcdf-465d-9906-7a330ca1e738\" Version=\"10\">\n\
             \t\t<TimecodeFormat>{tc_fmt}</TimecodeFormat>\n\
             \t\t<ClipName>Adjustment Layer</ClipName>\n\
             \t\t<MediaFrameRate>{frame_rate_ticks}</MediaFrameRate>\n\
             \t\t<CaptureMode>2</CaptureMode>\n\
             \t</ClipLoggingInfo>\n\
             \t<VideoClip ObjectID=\"{vc_id}\" ClassID=\"9308dbef-2440-4acb-9ab2-953b9a4e82ec\" Version=\"11\">\n\
             \t\t<Clip Version=\"19\">\n\
             \t\t\t<Node Version=\"1\">\n\
             \t\t\t\t<Properties Version=\"1\">\n\
             \t\t\t\t\t<BE.Prefs.SyntheticMedia.DefaultIsDropFrame>false</BE.Prefs.SyntheticMedia.DefaultIsDropFrame>\n\
             \t\t\t\t\t<asl.clip.label.name>BE.Prefs.LabelColors.3</asl.clip.label.name>\n\
             \t\t\t\t</Properties>\n\
             \t\t\t</Node>\n\
             \t\t\t<Source ObjectRef=\"{vms_id}\" />\n\
             \t\t\t<ClipID>{vc_guid}</ClipID>\n\
             \t\t\t<InUse>false</InUse>\n\
             \t\t\t<InPoint>0</InPoint>\n\
             \t\t\t<OutPoint>{default_out}</OutPoint>\n\
             \t\t</Clip>\n\
             \t</VideoClip>\n\
             \t<ClipChannelGroupVectorSerializer ObjectID=\"{ccgvs_id}\" ClassID=\"a3127a8c-95d4-456e-a7f5-171b3f922426\" Version=\"1\">\n\
             \t</ClipChannelGroupVectorSerializer>\n\
             \t<MasterClip ObjectUID=\"{master_clip_uid}\" ClassID=\"fb11c33a-b0a9-4465-aa94-b6d5db2628cf\" Version=\"12\">\n\
             \t\t<LoggingInfo ObjectRef=\"{log_id}\" />\n\
             \t\t<Clips Version=\"1\">\n\
             \t\t\t<Clip Index=\"0\" ObjectRef=\"{vc_id}\" />\n\
             \t\t</Clips>\n\
             \t\t<AudioClipChannelGroups ObjectRef=\"{ccgvs_id}\" />\n\
             \t\t<IsAdjustmentLayer>true</IsAdjustmentLayer>\n\
             \t\t<Name>Adjustment Layer</Name>\n\
             \t\t<MasterClipChangeVersion>1</MasterClipChangeVersion>\n\
             \t</MasterClip>\n\
             \t<ClipProjectItem ObjectUID=\"{clip_project_item_uid}\" ClassID=\"cb4e0ed7-aca1-4171-8525-e3658dec06dd\" Version=\"1\">\n\
             \t\t<ProjectItem Version=\"1\">\n\
             \t\t\t<Node Version=\"1\">\n\
             \t\t\t\t<Properties Version=\"1\">\n\
             \t\t\t\t\t<project.icon.view.grid.order>{grid_order}</project.icon.view.grid.order>\n\
             \t\t\t\t\t<Column.PropertyText.Label>BE.Prefs.LabelColors.3</Column.PropertyText.Label>\n\
             \t\t\t\t</Properties>\n\
             \t\t\t</Node>\n\
             \t\t\t<Name>Adjustment Layer</Name>\n\
             \t\t</ProjectItem>\n\
             \t\t<MasterClip ObjectURef=\"{master_clip_uid}\" />\n\
             \t</ClipProjectItem>\n"
        );

        MediaHandles {
            master_clip_uid,
            clip_project_item_uid,
            video_source_id: Some(vms_id),
            audio_source_id: None,
            markers_id,
            audio_channels: 0,
            audio_sample_rate: 48_000,
            frame_rate: fps,
            width,
            height,
        }
    }

    fn emit_caption_track(&mut self, captions: &[CaptionCueIr], seq_fps: FrameRate) -> String {
        let ds_id = self.alloc_id();
        let media_uid = self.alloc_uid();
        let dms_id = self.alloc_id();
        let log_id = self.alloc_id();
        let master_tc_id = self.alloc_id();
        let master_tc_guid = self.alloc_uid();
        let ccgvs_id = self.alloc_id();
        let mc_uid = self.alloc_uid();
        let track_uid = self.alloc_uid();
        let fps_ticks = seq_fps.ticks_per_frame();

        let _ = write!(
            self.nodes,
            "\t<DataStream ObjectID=\"{ds_id}\" ClassID=\"9e4e76eb-b72f-4b9b-9ea8-2887b1cc24fd\" Version=\"1\">\n\
             \t\t<Duration>{SYNTHETIC_INFINITE_DURATION}</Duration>\n\
             \t\t<FrameRate>{fps_ticks}</FrameRate>\n\
             \t</DataStream>\n\
             \t<Media ObjectUID=\"{media_uid}\" ClassID=\"7a5c103e-f3ac-4391-b6b4-7cc3d2f9a7ff\" Version=\"31\">\n\
             \t\t<DataStream ObjectRef=\"{ds_id}\" />\n\
             \t\t<ImplementationID>{SYNTHETIC_MEDIA_IMPL_ID}</ImplementationID>\n\
             \t\t<Title>SyntheticCaption</Title>\n\
             \t\t<ActualMediaFilePath>1396920390</ActualMediaFilePath>\n\
             \t\t<FilePath>1396920390</FilePath>\n\
             \t\t<Infinite>true</Infinite>\n\
             \t</Media>\n\
             \t<DataMediaSource ObjectID=\"{dms_id}\" ClassID=\"ff36343e-4ece-4d37-ab61-e99b758f9d30\" Version=\"1\">\n\
             \t\t<MediaSource Version=\"4\">\n\
             \t\t\t<Content Version=\"10\">\n\
             \t\t\t</Content>\n\
             \t\t\t<Media ObjectURef=\"{media_uid}\" />\n\
             \t\t</MediaSource>\n\
             \t\t<OriginalDuration>{SYNTHETIC_INFINITE_DURATION}</OriginalDuration>\n\
             \t</DataMediaSource>\n\
             \t<ClipLoggingInfo ObjectID=\"{log_id}\" ClassID=\"77ab7fdd-dcdf-465d-9906-7a330ca1e738\" Version=\"10\">\n\
             \t</ClipLoggingInfo>\n\
             \t<TranscriptClip ObjectID=\"{master_tc_id}\" ClassID=\"9e0179bb-153c-4884-b34b-eb7082f34384\" Version=\"2\">\n\
             \t\t<DataClip Version=\"1\">\n\
             \t\t\t<Clip Version=\"19\">\n\
             \t\t\t\t<Source ObjectRef=\"{dms_id}\" />\n\
             \t\t\t\t<ClipID>{master_tc_guid}</ClipID>\n\
             \t\t\t\t<InUse>false</InUse>\n\
             \t\t\t</Clip>\n\
             \t\t</DataClip>\n\
             \t</TranscriptClip>\n\
             \t<ClipChannelGroupVectorSerializer ObjectID=\"{ccgvs_id}\" ClassID=\"a3127a8c-95d4-456e-a7f5-171b3f922426\" Version=\"1\">\n\
             \t</ClipChannelGroupVectorSerializer>\n\
             \t<MasterClip ObjectUID=\"{mc_uid}\" ClassID=\"fb11c33a-b0a9-4465-aa94-b6d5db2628cf\" Version=\"12\">\n\
             \t\t<LoggingInfo ObjectRef=\"{log_id}\" />\n\
             \t\t<Clips Version=\"1\">\n\
             \t\t\t<Clip Index=\"0\" ObjectRef=\"{master_tc_id}\" />\n\
             \t\t</Clips>\n\
             \t\t<AudioClipChannelGroups ObjectRef=\"{ccgvs_id}\" />\n\
             \t\t<Name>SyntheticCaption</Name>\n\
             \t\t<MasterClipChangeVersion>0</MasterClipChangeVersion>\n\
             \t</MasterClip>\n"
        );

        let mut item_ids: Vec<u32> = Vec::with_capacity(captions.len());
        for cue in captions {
            let start_t = (cue.start_secs.max(0.0) * TICKS_PER_SECOND as f64).round() as i64;
            let end_t = (cue.end_secs.max(cue.start_secs + 0.04) * TICKS_PER_SECOND as f64).round() as i64;
            let in_t = SYNTHETIC_BASE_TICKS + start_t;
            let out_t = SYNTHETIC_BASE_TICKS + end_t;

            let chain_id = self.alloc_id();
            let tc_id = self.alloc_id();
            let tc_guid = self.alloc_uid();
            let sub_id = self.alloc_id();
            let blk_id = self.alloc_id();
            let item_id = self.alloc_id();
            let (blk_b64, blk_hash) = encode_caption_block_b64(&cue.text);

            let _ = write!(
                self.nodes,
                "\t<DataComponentChain ObjectID=\"{chain_id}\" ClassID=\"1d83b349-453e-4099-801d-6b23edae1724\" Version=\"1\">\n\
                 \t\t<ComponentChain Version=\"3\">\n\
                 \t\t</ComponentChain>\n\
                 \t</DataComponentChain>\n\
                 \t<TranscriptClip ObjectID=\"{tc_id}\" ClassID=\"9e0179bb-153c-4884-b34b-eb7082f34384\" Version=\"2\">\n\
                 \t\t<DataClip Version=\"1\">\n\
                 \t\t\t<Clip Version=\"19\">\n\
                 \t\t\t\t<Node Version=\"1\">\n\
                 \t\t\t\t\t<Properties Version=\"1\">\n\
                 \t\t\t\t\t\t<asl.clip.label.name>BE.Prefs.LabelColors.7</asl.clip.label.name>\n\
                 \t\t\t\t\t</Properties>\n\
                 \t\t\t\t</Node>\n\
                 \t\t\t\t<Source ObjectRef=\"{dms_id}\" />\n\
                 \t\t\t\t<ClipID>{tc_guid}</ClipID>\n\
                 \t\t\t\t<InPoint>{in_t}</InPoint>\n\
                 \t\t\t\t<OutPoint>{out_t}</OutPoint>\n\
                 \t\t\t</Clip>\n\
                 \t\t</DataClip>\n\
                 \t</TranscriptClip>\n\
                 \t<SubClip ObjectID=\"{sub_id}\" ClassID=\"e0c58dc9-dbdd-4166-aef7-5db7e3f22e84\" Version=\"6\">\n\
                 \t\t<Clip ObjectRef=\"{tc_id}\" />\n\
                 \t\t<MasterClip ObjectURef=\"{mc_uid}\" />\n\
                 \t\t<OrigChGrp>0</OrigChGrp>\n\
                 \t\t<Name>SyntheticCaption</Name>\n\
                 \t</SubClip>\n\
                 \t<Block ObjectID=\"{blk_id}\" ClassID=\"d3782b80-516f-47e3-a7e8-e83779f0ed01\" Version=\"1\">\n\
                 \t\t<FormattedTextData Encoding=\"base64\" BinaryHash=\"{blk_hash}\">{blk_b64}\n\
                 \t\t</FormattedTextData>\n\
                 \t</Block>\n\
                 \t<CaptionDataClipTrackItem ObjectID=\"{item_id}\" ClassID=\"541ba122-fe61-4350-abe5-040ed395006e\" Version=\"3\">\n\
                 \t\t<DataClipTrackItem Version=\"1\">\n\
                 \t\t\t<ClipTrackItem Version=\"8\">\n\
                 \t\t\t\t<ComponentOwner Version=\"1\">\n\
                 \t\t\t\t\t<Components ObjectRef=\"{chain_id}\" />\n\
                 \t\t\t\t</ComponentOwner>\n\
                 \t\t\t\t<TrackItem Version=\"4\">\n\
                 \t\t\t\t\t<Start>{start_t}</Start>\n\
                 \t\t\t\t\t<End>{end_t}</End>\n\
                 \t\t\t\t</TrackItem>\n\
                 \t\t\t\t<SubClip ObjectRef=\"{sub_id}\" />\n\
                 \t\t\t</ClipTrackItem>\n\
                 \t\t</DataClipTrackItem>\n\
                 \t\t<BlockVector Version=\"1\">\n\
                 \t\t\t<BlockVectorItem Index=\"0\" ObjectRef=\"{blk_id}\" />\n\
                 \t\t</BlockVector>\n\
                 \t</CaptionDataClipTrackItem>\n"
            );
            item_ids.push(item_id);
        }

        let mut items_xml = String::new();
        for (i, iid) in item_ids.iter().enumerate() {
            let _ = writeln!(
                items_xml,
                "\t\t\t\t\t<TrackItem Index=\"{i}\" ObjectRef=\"{iid}\" />"
            );
        }

        let _ = write!(
            self.nodes,
            "\t<CaptionDataClipTrack ObjectUID=\"{track_uid}\" ClassID=\"b9d20db2-f229-482d-87fd-10f1fa157107\" Version=\"1\">\n\
             \t\t<DataClipTrack Version=\"1\">\n\
             \t\t\t<ClipTrack Version=\"2\">\n\
             \t\t\t\t<Track Version=\"4\">\n\
             \t\t\t\t\t<Node Version=\"1\">\n\
             \t\t\t\t\t\t<Properties Version=\"1\">\n\
             \t\t\t\t\t\t\t<TL.SQTrackExpanded>0</TL.SQTrackExpanded>\n\
             \t\t\t\t\t\t\t<TL.SQTrackExpandedHeight>25</TL.SQTrackExpandedHeight>\n\
             \t\t\t\t\t\t\t<TL.SQTrackShy>0</TL.SQTrackShy>\n\
             \t\t\t\t\t\t</Properties>\n\
             \t\t\t\t\t</Node>\n\
             \t\t\t\t\t<MediaType>{MEDIA_TYPE_DATA}</MediaType>\n\
             \t\t\t\t\t<ID>1</ID>\n\
             \t\t\t\t\t<Index>0</Index>\n\
             \t\t\t\t</Track>\n\
             \t\t\t\t<ClipItems Version=\"3\">\n\
             \t\t\t\t\t<TrackItems Version=\"1\">\n\
             {items_xml}\
             \t\t\t\t\t</TrackItems>\n\
             \t\t\t\t\t<MediaType>{MEDIA_TYPE_DATA}</MediaType>\n\
             \t\t\t\t\t<Index>0</Index>\n\
             \t\t\t\t</ClipItems>\n\
             \t\t\t\t<TransitionItems Version=\"3\">\n\
             \t\t\t\t\t<MediaType>{MEDIA_TYPE_DATA}</MediaType>\n\
             \t\t\t\t\t<Index>0</Index>\n\
             \t\t\t\t</TransitionItems>\n\
             \t\t\t</ClipTrack>\n\
             \t\t</DataClipTrack>\n\
             \t\t<CaptionDataTemplateStyle Encoding=\"base64\" BinaryHash=\"{CAPTION_TEMPLATE_HASH}\">{CAPTION_TEMPLATE_B64}\n\
             \t\t</CaptionDataTemplateStyle>\n\
             \t</CaptionDataClipTrack>\n"
        );

        track_uid
    }

    fn emit_sequence(
        &mut self,
        seq: &SequenceIr,
        media_handles: &HashMap<String, MediaHandles>,
        seq_handles: &HashMap<String, SequenceHandles>,
        adj_layer_handle: Option<&MediaHandles>,
        grid_order: usize,
    ) -> SequenceHandles {
        let seq_uid = self.alloc_uid();
        let seq_num_id = self.alloc_seq_id();
        let seq_fps = seq.frame_rate;
        let seq_frame_ticks = seq_fps.ticks_per_frame();
        let audio_rate_ticks = audio_sample_ticks(seq.audio_sample_rate);
        let vdf = seq_fps.video_display_format(seq.drop_frame);
        let zero_point = seq_fps.frames_to_ticks(seq.start_timecode_frames);
        let seq_dur_ticks = seq_fps.frames_to_ticks(seq.duration_frames.max(1));
        let preview_guid = seq_fps.preview_format_guid(seq.width, seq.height);
        let seq_name = escape_xml(&seq.name);

        // Track xml_id -> emitted TrackItem ObjectID so we can emit `<Link>` entries cleanly
        let mut xml_id_to_track_item_id: HashMap<String, u32> = HashMap::new();
        let mut linked_xml_ids: HashSet<String> = HashSet::new();
        for lg in &seq.links {
            for cid in &lg.clip_xml_ids {
                linked_xml_ids.insert(cid.clone());
            }
        }

        // --- VIDEO TRACKS ---
        let mut video_track_uids: Vec<String> = Vec::new();
        let v_tracks: Vec<&VideoTrackIr> = if seq.video_tracks.is_empty() {
            Vec::new()
        } else {
            seq.video_tracks.iter().collect()
        };

        let track_count_v = v_tracks.len().max(1);
        for t_idx in 0..track_count_v {
            let track_uid = self.alloc_uid();
            video_track_uids.push(track_uid.clone());

            let mut clip_item_ids: Vec<u32> = Vec::new();
            let mut trans_item_ids: Vec<u32> = Vec::new();

            if let Some(track) = v_tracks.get(t_idx) {
                // Pre-allocate Transition ObjectIDs so VideoClipTrackItem Head/TailTransition can reference them
                for _ in &track.transitions {
                    trans_item_ids.push(self.alloc_id());
                }

                // Emit VideoTransitionTrackItems
                for (tr_i, tr) in track.transitions.iter().enumerate() {
                    let tr_id = trans_item_ids[tr_i];
                    let start_t = seq_fps.frames_to_ticks(tr.start_frame);
                    let end_t = seq_fps.frames_to_ticks(tr.end_frame);
                    let align_t = seq_fps.frames_to_ticks((tr.cut_frame - tr.start_frame).max(0));
                    let tr_name = escape_xml(&tr.name);
                    let start_tag = if start_t > 0 {
                        format!("\t\t\t\t<Start>{start_t}</Start>\n")
                    } else {
                        String::new()
                    };

                    // Universal built-in Premiere Cross Dissolve (works on ALL Premiere versions without third-party plugins)
                    let filter_id = self.alloc_id();
                    let _ = write!(
                        self.nodes,
                        "\t<VideoFilterComponent ObjectID=\"{filter_id}\" ClassID=\"d10da199-beea-4dd1-b941-ed3a78766d50\" Version=\"9\">\n\
                         \t\t<Component Version=\"7\">\n\
                         \t\t\t<DisplayName>{tr_name}</DisplayName>\n\
                         \t\t</Component>\n\
                         \t\t<VideoFilterType>2</VideoFilterType>\n\
                         \t\t<MatchName>AE.ADBE Cross Dissolve</MatchName>\n\
                         \t</VideoFilterComponent>\n\
                         \t<VideoTransitionTrackItem ObjectID=\"{tr_id}\" ClassID=\"3eeaed31-f78e-4144-b8e8-077656517181\" Version=\"6\">\n\
                         \t\t<TransitionTrackItem Version=\"3\">\n\
                         \t\t\t<TrackItem Version=\"4\">\n\
                         \t\t\t\t<MediaType>{MEDIA_TYPE_VIDEO}</MediaType>\n\
                         \t\t\t\t<Type>2</Type>\n\
                         {start_tag}\
                         \t\t\t\t<End>{end_t}</End>\n\
                         \t\t\t\t<TrackRefCount>1</TrackRefCount>\n\
                         \t\t\t\t<TrackIndex>{t_idx}</TrackIndex>\n\
                         \t\t\t</TrackItem>\n\
                         \t\t\t<DisplayName>{tr_name}</DisplayName>\n\
                         \t\t\t<Alignment>{align_t}</Alignment>\n\
                         \t\t\t<HasIncomingClip>{}</HasIncomingClip>\n\
                         \t\t\t<MatchName>AE.ADBE Cross Dissolve</MatchName>\n\
                         \t\t\t<HasOutgoingClip>{}</HasOutgoingClip>\n\
                         \t\t</TransitionTrackItem>\n\
                         \t\t<VideoFilterComponent ObjectRef=\"{filter_id}\" />\n\
                         \t\t<SequenceID>{seq_num_id}</SequenceID>\n\
                         \t</VideoTransitionTrackItem>\n",
                        tr.has_incoming_clip, tr.has_outgoing_clip
                    );
                }

                // Emit VideoClipTrackItems
                for clip in &track.clips {
                    let (vs_id, master_clip_uid, base_markers_id, src_fps, src_w, src_h) =
                        if clip.is_adjustment_layer {
                            let Some(ah) = adj_layer_handle else {
                                continue;
                            };
                            let Some(vs_id) = ah.video_source_id else {
                                continue;
                            };
                            (
                                vs_id,
                                ah.master_clip_uid.as_str(),
                                ah.markers_id,
                                ah.frame_rate,
                                ah.width,
                                ah.height,
                            )
                        } else if let Some(ns_id) = clip.nested_sequence_id.as_deref() {
                            let Some(sh) = seq_handles.get(ns_id) else {
                                continue;
                            };
                            (
                                sh.video_source_id,
                                sh.master_clip_uid.as_str(),
                                sh.markers_id,
                                sh.frame_rate,
                                sh.width,
                                sh.height,
                            )
                        } else {
                            let Some(mh) = media_handles.get(&clip.media_id) else {
                                continue;
                            };
                            let Some(vs_id) = mh.video_source_id else {
                                continue;
                            };
                            (
                                vs_id,
                                mh.master_clip_uid.as_str(),
                                mh.markers_id,
                                mh.frame_rate,
                                mh.width,
                                mh.height,
                            )
                        };

                    let start_t = seq_fps.frames_to_ticks(clip.start_frame);
                    let end_t = seq_fps.frames_to_ticks(clip.end_frame);

                    let has_time_remap = clip.time_remap_keyframes.len() >= 2;
                    // Compute source InPoint/OutPoint in ticks using clip's frame rate
                    let (in_t, out_t) = if clip.is_adjustment_layer {
                        let dur_t = (end_t - start_t).max(seq_frame_ticks);
                        (SYNTHETIC_BASE_TICKS, SYNTHETIC_BASE_TICKS + dur_t)
                    } else if !has_time_remap && (clip.speed - 1.0).abs() > 1e-4 {
                        let in_adj = ((clip.in_frame as f64) * clip.speed).round() as i64;
                        let out_adj = ((clip.out_frame as f64) * clip.speed).round() as i64;
                        (
                            clip.frame_rate.frames_to_ticks(in_adj),
                            clip.frame_rate.frames_to_ticks(out_adj),
                        )
                    } else {
                        (
                            clip.frame_rate.frames_to_ticks(clip.in_frame),
                            clip.frame_rate.frames_to_ticks(clip.out_frame),
                        )
                    };

                    let time_remap_tag = if has_time_remap {
                        let tr_id = self.emit_time_remapping(&clip.time_remap_keyframes);
                        format!("\t\t\t<TimeRemapping ObjectRef=\"{tr_id}\" />\n")
                    } else {
                        String::new()
                    };

                    let clip_markers_id = if clip.markers.is_empty() {
                        base_markers_id
                    } else {
                        self.emit_markers(&clip.markers, clip.frame_rate)
                    };

                    let vc_id = self.alloc_id();
                    let vc_guid = self.alloc_uid();
                    let speed_tag = if !has_time_remap && (clip.speed - 1.0).abs() > 1e-4 {
                        format!("\t\t\t<PlaybackSpeed>{:.6}</PlaybackSpeed>\n", clip.speed)
                    } else {
                        String::new()
                    };
                    let rev_tag = if clip.reverse {
                        "\t\t\t<Reverse>true</Reverse>\n"
                    } else {
                        ""
                    };
                    let label_idx = clip.label_color_index.or(if clip.is_adjustment_layer {
                        Some(3)
                    } else {
                        None
                    });
                    let node_props_tag = if let Some(lidx) = label_idx {
                        let synth_prop = if clip.is_adjustment_layer {
                            "\t\t\t\t\t<BE.Prefs.SyntheticMedia.DefaultIsDropFrame>false</BE.Prefs.SyntheticMedia.DefaultIsDropFrame>\n"
                        } else {
                            ""
                        };
                        format!(
                            "\t\t\t<Node Version=\"1\">\n\
                             \t\t\t\t<Properties Version=\"1\">\n\
                             {synth_prop}\
                             \t\t\t\t\t<asl.clip.label.name>BE.Prefs.LabelColors.{lidx}</asl.clip.label.name>\n\
                             \t\t\t\t</Properties>\n\
                             \t\t\t</Node>\n"
                        )
                    } else {
                        String::new()
                    };
                    let adj_layer_tag = if clip.is_adjustment_layer {
                        "\t\t<AdjustmentLayer>true</AdjustmentLayer>\n"
                    } else {
                        "\t\t<PosterFrame>0</PosterFrame>\n"
                    };
                    let _ = write!(
                        self.nodes,
                        "\t<VideoClip ObjectID=\"{vc_id}\" ClassID=\"9308dbef-2440-4acb-9ab2-953b9a4e82ec\" Version=\"11\">\n\
                         \t\t<Clip Version=\"19\">\n\
                         {node_props_tag}\
                         \t\t\t<MarkerOwner Version=\"1\">\n\
                         \t\t\t\t<Markers ObjectRef=\"{clip_markers_id}\" />\n\
                         \t\t\t</MarkerOwner>\n\
                         \t\t\t<Source ObjectRef=\"{vs_id}\" />\n\
                         {time_remap_tag}\
                         \t\t\t<ClipID>{vc_guid}</ClipID>\n\
                         \t\t\t<FrameRate>{}</FrameRate>\n\
                         \t\t\t<InPoint>{in_t}</InPoint>\n\
                         \t\t\t<OutPoint>{out_t}</OutPoint>\n\
                         {speed_tag}{rev_tag}\
                         \t\t</Clip>\n\
                         {adj_layer_tag}\
                         \t</VideoClip>\n",
                        if has_time_remap {
                            clip.frame_rate.ticks_per_frame()
                        } else {
                            src_fps.ticks_per_frame()
                        }
                    );

                    let subclip_id = self.alloc_id();
                    let clip_name = escape_xml(&clip.name);
                    let _ = write!(
                        self.nodes,
                        "\t<SubClip ObjectID=\"{subclip_id}\" ClassID=\"e0c58dc9-dbdd-4166-aef7-5db7e3f22e84\" Version=\"6\">\n\
                         \t\t<Clip ObjectRef=\"{vc_id}\" />\n\
                         \t\t<MasterClip ObjectURef=\"{master_clip_uid}\" />\n\
                         \t\t<OrigChGrp>0</OrigChGrp>\n\
                         \t\t<Name>{clip_name}</Name>\n\
                         \t</SubClip>\n"
                    );

                    let comp_chain_id = self.emit_clip_video_component_chain(
                        &clip.motion,
                        &clip.crop,
                        clip.blend_mode.as_deref(),
                        clip.flip_horizontal,
                        clip.flip_vertical,
                        clip.opacity,
                        &clip.opacity_keyframes,
                        clip.frame_rate,
                        seq_num_id,
                    );

                    let vti_id = self.alloc_id();
                    let start_tag = if start_t > 0 {
                        format!("\t\t\t\t<Start>{start_t}</Start>\n")
                    } else {
                        String::new()
                    };
                    let head_tag = clip
                        .head_transition_idx
                        .and_then(|i| trans_item_ids.get(i))
                        .map(|tid| format!("\t\t\t<HeadTransition ObjectRef=\"{tid}\" />\n"))
                        .unwrap_or_default();
                    let tail_tag = clip
                        .tail_transition_idx
                        .and_then(|i| trans_item_ids.get(i))
                        .map(|tid| format!("\t\t\t<TailTransition ObjectRef=\"{tid}\" />\n"))
                        .unwrap_or_default();
                    let disabled_tag = if !clip.enabled {
                        "\t\t\t<Disabled>true</Disabled>\n"
                    } else {
                        ""
                    };
                    let link_ref_count = if linked_xml_ids.contains(&clip.xml_id) {
                        1
                    } else {
                        0
                    };

                    let _ = write!(
                        self.nodes,
                        "\t<VideoClipTrackItem ObjectID=\"{vti_id}\" ClassID=\"368b0406-29e3-4923-9fcd-094fbf9a1089\" Version=\"8\">\n\
                         \t\t<ClipTrackItem Version=\"8\">\n\
                         \t\t\t<ComponentOwner Version=\"1\">\n\
                         \t\t\t\t<Components ObjectRef=\"{comp_chain_id}\" />\n\
                         \t\t\t</ComponentOwner>\n\
                         \t\t\t<TrackItem Version=\"4\">\n\
                         \t\t\t\t<MediaType>{MEDIA_TYPE_VIDEO}</MediaType>\n\
                         \t\t\t\t<Type>1</Type>\n\
                         {start_tag}\
                         \t\t\t\t<End>{end_t}</End>\n\
                         \t\t\t\t<TrackRefCount>1</TrackRefCount>\n\
                         \t\t\t\t<TrackIndex>{t_idx}</TrackIndex>\n\
                         \t\t\t</TrackItem>\n\
                         \t\t\t<SubClip ObjectRef=\"{subclip_id}\" />\n\
                         {head_tag}{tail_tag}{disabled_tag}\
                         \t\t\t<LinkRefCount>{link_ref_count}</LinkRefCount>\n\
                         \t\t\t<GroupRefCount>0</GroupRefCount>\n\
                         \t\t</ClipTrackItem>\n\
                         \t\t<ToneMapSettings>{{\"peak\":-1,\"version\":2}}</ToneMapSettings>\n\
                         \t\t<FrameRect>0,0,{src_w},{src_h}</FrameRect>\n\
                         \t\t<PixelAspectRatio>1,1</PixelAspectRatio>\n\
                         \t</VideoClipTrackItem>\n"
                    );

                    xml_id_to_track_item_id.insert(clip.xml_id.clone(), vti_id);
                    clip_item_ids.push(vti_id);
                }
            }

            let mut clip_items_xml = String::new();
            if !clip_item_ids.is_empty() {
                clip_items_xml.push_str("\t\t\t\t<TrackItems Version=\"1\">\n");
                for (i, cid) in clip_item_ids.iter().enumerate() {
                    let _ = writeln!(
                        clip_items_xml,
                        "\t\t\t\t\t<TrackItem Index=\"{i}\" ObjectRef=\"{cid}\" />"
                    );
                }
                clip_items_xml.push_str("\t\t\t\t</TrackItems>\n");
            }

            let mut trans_items_xml = String::new();
            if !trans_item_ids.is_empty() {
                trans_items_xml.push_str("\t\t\t\t<TrackItems Version=\"1\">\n");
                for (i, tid) in trans_item_ids.iter().enumerate() {
                    let _ = writeln!(
                        trans_items_xml,
                        "\t\t\t\t\t<TrackItem Index=\"{i}\" ObjectRef=\"{tid}\" />"
                    );
                }
                trans_items_xml.push_str("\t\t\t\t</TrackItems>\n");
            }

            let track_id_num = t_idx + 1;
            let locked_tag = v_tracks
                .get(t_idx)
                .filter(|t| t.locked)
                .map(|_| "\t\t\t\t<IsLocked>true</IsLocked>\n")
                .unwrap_or("");
            let muted_tag = v_tracks
                .get(t_idx)
                .filter(|t| !t.enabled)
                .map(|_| "\t\t\t\t<IsMuted>true</IsMuted>\n")
                .unwrap_or("");

            let _ = write!(
                self.nodes,
                "\t<VideoClipTrack ObjectUID=\"{track_uid}\" ClassID=\"f68dcd81-8805-11d5-af2d-9bfa89d4ddd4\" Version=\"1\">\n\
                 \t\t<ClipTrack Version=\"2\">\n\
                 \t\t\t<Track Version=\"4\">\n\
                 \t\t\t\t<Node Version=\"1\">\n\
                 \t\t\t\t\t<Properties Version=\"1\">\n\
                 \t\t\t\t\t\t<MZ.TrackTargeted>1</MZ.TrackTargeted>\n\
                 \t\t\t\t\t</Properties>\n\
                 \t\t\t\t</Node>\n\
                 \t\t\t\t<MediaType>{MEDIA_TYPE_VIDEO}</MediaType>\n\
                 \t\t\t\t<ID>{track_id_num}</ID>\n\
                 \t\t\t\t<Index>{t_idx}</Index>\n\
                 {locked_tag}{muted_tag}\
                 \t\t\t</Track>\n\
                 \t\t\t<ClipItems Version=\"3\">\n\
                 {clip_items_xml}\
                 \t\t\t\t<MediaType>{MEDIA_TYPE_VIDEO}</MediaType>\n\
                 \t\t\t\t<Index>{t_idx}</Index>\n\
                 \t\t\t</ClipItems>\n\
                 \t\t\t<TransitionItems Version=\"3\">\n\
                 {trans_items_xml}\
                 \t\t\t\t<MediaType>{MEDIA_TYPE_VIDEO}</MediaType>\n\
                 \t\t\t\t<Index>{t_idx}</Index>\n\
                 \t\t\t</TransitionItems>\n\
                 \t\t</ClipTrack>\n\
                 \t</VideoClipTrack>\n"
            );
        }

        let vtg_comp_chain = self.emit_empty_video_component_chain(seq_num_id);
        let vtg_id = self.alloc_id();
        let mut v_track_refs = String::new();
        for (i, uid) in video_track_uids.iter().enumerate() {
            let _ = writeln!(v_track_refs, "\t\t\t\t<Track Index=\"{i}\" ObjectURef=\"{uid}\" />");
        }
        let next_v_track_id = video_track_uids.len() + 1;
        let _ = write!(
            self.nodes,
            "\t<VideoTrackGroup ObjectID=\"{vtg_id}\" ClassID=\"9e9abf7a-0918-49c2-91ae-991b5dde77bb\" Version=\"13\">\n\
             \t\t<TrackGroup Version=\"1\">\n\
             \t\t\t<Tracks Version=\"1\">\n\
             {v_track_refs}\
             \t\t\t</Tracks>\n\
             \t\t\t<NextTrackID>{next_v_track_id}</NextTrackID>\n\
             \t\t\t<FrameRate>{seq_frame_ticks}</FrameRate>\n\
             \t\t</TrackGroup>\n\
             \t\t<ColorManagementSettings>{{\"enableLogColorManagement\":2}}</ColorManagementSettings>\n\
             \t\t<EnablePT>true</EnablePT>\n\
             \t\t<FrameRect>0,0,{w},{h}</FrameRect>\n\
             \t\t<OutputColorSpace>{{\"baseColorProfile\":{{\"colorProfileName\":\"BT.709,8-bit,Display-Referred\"}},\"baseProfileType\":1}}</OutputColorSpace>\n\
             \t\t<ComponentOwner Version=\"1\">\n\
             \t\t\t<Components ObjectRef=\"{vtg_comp_chain}\" />\n\
             \t\t</ComponentOwner>\n\
             \t</VideoTrackGroup>\n",
            w = seq.width,
            h = seq.height
        );

        // --- AUDIO TRACKS ---
        let mut audio_track_uids: Vec<String> = Vec::new();
        let a_tracks: Vec<&AudioTrackIr> = seq.audio_tracks.iter().collect();
        let track_count_a = a_tracks.len().max(1);

        for t_idx in 0..track_count_a {
            let track_uid = self.alloc_uid();
            audio_track_uids.push(track_uid.clone());
            let mut clip_item_ids: Vec<u32> = Vec::new();
            let mut trans_item_ids: Vec<u32> = Vec::new();

            if let Some(track) = a_tracks.get(t_idx) {
                for _ in &track.transitions {
                    trans_item_ids.push(self.alloc_id());
                }

                for (tr_i, tr) in track.transitions.iter().enumerate() {
                    let tr_id = trans_item_ids[tr_i];
                    let start_t = seq_fps.frames_to_ticks(tr.start_frame);
                    let end_t = seq_fps.frames_to_ticks(tr.end_frame);
                    let align_t = seq_fps.frames_to_ticks((tr.cut_frame - tr.start_frame).max(0));
                    let tr_name = escape_xml(&tr.name);
                    let start_tag = if start_t > 0 {
                        format!("\t\t\t\t<Start>{start_t}</Start>\n")
                    } else {
                        String::new()
                    };

                    let _ = write!(
                        self.nodes,
                        "\t<AudioTransitionTrackItem ObjectID=\"{tr_id}\" ClassID=\"23f687b6-9c5a-42f4-bea1-e7b3e28e7082\" Version=\"4\">\n\
                         \t\t<TransitionTrackItem Version=\"3\">\n\
                         \t\t\t<TrackItem Version=\"4\">\n\
                         \t\t\t\t<MediaType>{MEDIA_TYPE_AUDIO}</MediaType>\n\
                         \t\t\t\t<Type>2</Type>\n\
                         {start_tag}\
                         \t\t\t\t<End>{end_t}</End>\n\
                         \t\t\t\t<TrackIndex>{t_idx}</TrackIndex>\n\
                         \t\t\t\t<TrackRefCount>1</TrackRefCount>\n\
                         \t\t\t</TrackItem>\n\
                         \t\t\t<DisplayName>{tr_name}</DisplayName>\n\
                         \t\t\t<Alignment>{align_t}</Alignment>\n\
                         \t\t\t<HasIncomingClip>{}</HasIncomingClip>\n\
                         \t\t\t<MatchName>{tr_name}</MatchName>\n\
                         \t\t\t<HasOutgoingClip>{}</HasOutgoingClip>\n\
                         \t\t</TransitionTrackItem>\n\
                         \t\t<AudioChannelLayout>[{{\"channellabel\":100}},{{\"channellabel\":101}}]</AudioChannelLayout>\n\
                         \t</AudioTransitionTrackItem>\n",
                        tr.has_incoming_clip, tr.has_outgoing_clip
                    );
                }

                for clip in &track.clips {
                    let (as_id, master_clip_uid, base_markers_id, src_channels, src_sample_rate) =
                        if let Some(ns_id) = clip.nested_sequence_id.as_deref() {
                            let Some(sh) = seq_handles.get(ns_id) else {
                                continue;
                            };
                            (
                                sh.audio_source_id,
                                sh.master_clip_uid.as_str(),
                                sh.markers_id,
                                2u32,
                                sh.audio_sample_rate,
                            )
                        } else {
                            let Some(mh) = media_handles.get(&clip.media_id) else {
                                continue;
                            };
                            let Some(as_id) = mh.audio_source_id else {
                                continue;
                            };
                            (
                                as_id,
                                mh.master_clip_uid.as_str(),
                                mh.markers_id,
                                mh.audio_channels,
                                mh.audio_sample_rate,
                            )
                        };

                    let start_t = seq_fps.frames_to_ticks(clip.start_frame);
                    let end_t = seq_fps.frames_to_ticks(clip.end_frame);
                    let in_t = clip.frame_rate.frames_to_ticks(clip.in_frame);
                    let out_t = clip.frame_rate.frames_to_ticks(clip.out_frame);
                    let clip_audio_rate = audio_sample_ticks(src_sample_rate);

                    let stereo_clip = clip.channel_count >= 2 && src_channels >= 2;
                    let mut sec_refs = String::new();
                    if stereo_clip {
                        for ch in 0..2u32 {
                            let sec_id = self.alloc_id();
                            let _ = write!(
                                self.nodes,
                                "\t<SecondaryContent ObjectID=\"{sec_id}\" ClassID=\"f9d004b5-cb04-4e2f-af6f-64fadc2c4be9\" Version=\"1\">\n\
                                 \t\t<Content ObjectRef=\"{as_id}\" />\n\
                                 \t\t<ChannelIndex>{ch}</ChannelIndex>\n\
                                 \t</SecondaryContent>\n"
                            );
                            let _ = writeln!(
                                sec_refs,
                                "\t\t\t<SecondaryContentItem Index=\"{ch}\" ObjectRef=\"{sec_id}\" />"
                            );
                        }
                    } else {
                        let ch_idx = (clip.source_channel_index.saturating_sub(1))
                            .min(src_channels.saturating_sub(1));
                        let sec_id = self.alloc_id();
                        let _ = write!(
                            self.nodes,
                            "\t<SecondaryContent ObjectID=\"{sec_id}\" ClassID=\"f9d004b5-cb04-4e2f-af6f-64fadc2c4be9\" Version=\"1\">\n\
                             \t\t<Content ObjectRef=\"{as_id}\" />\n\
                             \t\t<ChannelIndex>{ch_idx}</ChannelIndex>\n\
                             \t</SecondaryContent>\n"
                        );
                        let _ = writeln!(
                            sec_refs,
                            "\t\t\t<SecondaryContentItem Index=\"0\" ObjectRef=\"{sec_id}\" />"
                        );
                    }

                    let clip_layout = if stereo_clip {
                        r#"[{"channellabel":100},{"channellabel":101}]"#
                    } else {
                        r#"[{"channellabel":0}]"#
                    };

                    let ac_id = self.alloc_id();
                    let ac_guid = self.alloc_uid();
                    let speed_tag = if (clip.speed - 1.0).abs() > 1e-4 {
                        format!("\t\t\t<PlaybackSpeed>{:.6}</PlaybackSpeed>\n", clip.speed)
                    } else {
                        String::new()
                    };
                    let _ = write!(
                        self.nodes,
                        "\t<AudioClip ObjectID=\"{ac_id}\" ClassID=\"b8830d03-de02-41ee-84ec-fe566dc70cd9\" Version=\"8\">\n\
                         \t\t<Clip Version=\"19\">\n\
                         \t\t\t<MarkerOwner Version=\"1\">\n\
                         \t\t\t\t<Markers ObjectRef=\"{base_markers_id}\" />\n\
                         \t\t\t</MarkerOwner>\n\
                         \t\t\t<Source ObjectRef=\"{as_id}\" />\n\
                         \t\t\t<ClipID>{ac_guid}</ClipID>\n\
                         \t\t\t<FrameRate>{clip_audio_rate}</FrameRate>\n\
                         \t\t\t<InPoint>{in_t}</InPoint>\n\
                         \t\t\t<OutPoint>{out_t}</OutPoint>\n\
                         {speed_tag}\
                         \t\t</Clip>\n\
                         \t\t<SecondaryContents Version=\"1\">\n\
                         {sec_refs}\
                         \t\t</SecondaryContents>\n\
                         \t\t<AudioChannelLayout>{clip_layout}</AudioChannelLayout>\n\
                         \t</AudioClip>\n"
                    );

                    let subclip_id = self.alloc_id();
                    let clip_name = escape_xml(&clip.name);
                    let _ = write!(
                        self.nodes,
                        "\t<SubClip ObjectID=\"{subclip_id}\" ClassID=\"e0c58dc9-dbdd-4166-aef7-5db7e3f22e84\" Version=\"6\">\n\
                         \t\t<Clip ObjectRef=\"{ac_id}\" />\n\
                         \t\t<MasterClip ObjectURef=\"{master_clip_uid}\" />\n\
                         \t\t<OrigChGrp>0</OrigChGrp>\n\
                         \t\t<Name>{clip_name}</Name>\n\
                         \t</SubClip>\n"
                    );

                    let comp_chain_id = self.emit_clip_audio_volume_chain(
                        clip.level,
                        &clip.level_keyframes,
                        clip.frame_rate,
                        stereo_clip,
                        audio_rate_ticks,
                    );

                    let ati_id = self.alloc_id();
                    let ati_guid = self.alloc_uid();
                    let start_tag = if start_t > 0 {
                        format!("\t\t\t\t<Start>{start_t}</Start>\n")
                    } else {
                        String::new()
                    };
                    let head_tag = clip
                        .head_transition_idx
                        .and_then(|i| trans_item_ids.get(i))
                        .map(|tid| format!("\t\t\t<HeadTransition ObjectRef=\"{tid}\" />\n"))
                        .unwrap_or_default();
                    let tail_tag = clip
                        .tail_transition_idx
                        .and_then(|i| trans_item_ids.get(i))
                        .map(|tid| format!("\t\t\t<TailTransition ObjectRef=\"{tid}\" />\n"))
                        .unwrap_or_default();
                    let disabled_tag = if !clip.enabled {
                        "\t\t\t<Disabled>true</Disabled>\n"
                    } else {
                        ""
                    };
                    let link_ref_count = if linked_xml_ids.contains(&clip.xml_id) {
                        1
                    } else {
                        0
                    };

                    let _ = write!(
                        self.nodes,
                        "\t<AudioClipTrackItem ObjectID=\"{ati_id}\" ClassID=\"064ec682-9ba6-11d5-af2d-9ca32c7d6164\" Version=\"11\">\n\
                         \t\t<ClipTrackItem Version=\"8\">\n\
                         \t\t\t<ComponentOwner Version=\"1\">\n\
                         \t\t\t\t<Components ObjectRef=\"{comp_chain_id}\" />\n\
                         \t\t\t</ComponentOwner>\n\
                         \t\t\t<TrackItem Version=\"4\">\n\
                         \t\t\t\t<MediaType>{MEDIA_TYPE_AUDIO}</MediaType>\n\
                         \t\t\t\t<Type>1</Type>\n\
                         {start_tag}\
                         \t\t\t\t<End>{end_t}</End>\n\
                         \t\t\t\t<TrackRefCount>1</TrackRefCount>\n\
                         \t\t\t\t<TrackIndex>{t_idx}</TrackIndex>\n\
                         \t\t\t</TrackItem>\n\
                         \t\t\t<SubClip ObjectRef=\"{subclip_id}\" />\n\
                         {head_tag}{tail_tag}{disabled_tag}\
                         \t\t\t<LinkRefCount>{link_ref_count}</LinkRefCount>\n\
                         \t\t\t<GroupRefCount>0</GroupRefCount>\n\
                         \t\t</ClipTrackItem>\n\
                         \t\t<ID>{ati_guid}</ID>\n\
                         \t</AudioClipTrackItem>\n"
                    );

                    xml_id_to_track_item_id.insert(clip.xml_id.clone(), ati_id);
                    clip_item_ids.push(ati_id);
                }
            }

            let mut clip_items_xml = String::new();
            if !clip_item_ids.is_empty() {
                clip_items_xml.push_str("\t\t\t\t<TrackItems Version=\"1\">\n");
                for (i, cid) in clip_item_ids.iter().enumerate() {
                    let _ = writeln!(
                        clip_items_xml,
                        "\t\t\t\t\t<TrackItem Index=\"{i}\" ObjectRef=\"{cid}\" />"
                    );
                }
                clip_items_xml.push_str("\t\t\t\t</TrackItems>\n");
            }

            let mut trans_items_xml = String::new();
            if !trans_item_ids.is_empty() {
                trans_items_xml.push_str("\t\t\t\t<TrackItems Version=\"1\">\n");
                for (i, tid) in trans_item_ids.iter().enumerate() {
                    let _ = writeln!(
                        trans_items_xml,
                        "\t\t\t\t\t<TrackItem Index=\"{i}\" ObjectRef=\"{tid}\" />"
                    );
                }
                trans_items_xml.push_str("\t\t\t\t</TrackItems>\n");
            }

            let track_chain = self.emit_track_audio_chain(audio_rate_ticks);
            let track_pan = a_tracks
                .get(t_idx)
                .map(|t| resolve_audio_track_pan(&seq.name, t_idx, t).0)
                .unwrap_or(0.0);
            let panner_id = self.emit_stereo_panner(audio_rate_ticks, (track_pan + 1.0) * 0.5);
            let audio_track_guid = self.alloc_uid();
            let track_id_num = t_idx + 2; // ID=1 is reserved for AudioMixTrack
            let locked_tag = a_tracks
                .get(t_idx)
                .filter(|t| t.locked)
                .map(|_| "\t\t\t\t<IsLocked>true</IsLocked>\n")
                .unwrap_or("");
            let muted_tag = a_tracks
                .get(t_idx)
                .filter(|t| !t.enabled)
                .map(|_| "\t\t\t\t<IsMuted>true</IsMuted>\n")
                .unwrap_or("");

            let _ = write!(
                self.nodes,
                "\t<AudioClipTrack ObjectUID=\"{track_uid}\" ClassID=\"097f6203-99ae-11d5-84f2-8cf14bde7040\" Version=\"7\">\n\
                 \t\t<ClipTrack Version=\"2\">\n\
                 \t\t\t<Track Version=\"4\">\n\
                 \t\t\t\t<Node Version=\"1\">\n\
                 \t\t\t\t\t<Properties Version=\"1\">\n\
                 \t\t\t\t\t\t<MZ.TrackTargeted>1</MZ.TrackTargeted>\n\
                 \t\t\t\t\t</Properties>\n\
                 \t\t\t\t</Node>\n\
                 \t\t\t\t<MediaType>{MEDIA_TYPE_AUDIO}</MediaType>\n\
                 \t\t\t\t<ID>{track_id_num}</ID>\n\
                 \t\t\t\t<Index>{t_idx}</Index>\n\
                 {locked_tag}{muted_tag}\
                 \t\t\t</Track>\n\
                 \t\t\t<ClipItems Version=\"3\">\n\
                 {clip_items_xml}\
                 \t\t\t\t<MediaType>{MEDIA_TYPE_AUDIO}</MediaType>\n\
                 \t\t\t\t<Index>{t_idx}</Index>\n\
                 \t\t\t</ClipItems>\n\
                 \t\t\t<TransitionItems Version=\"3\">\n\
                 {trans_items_xml}\
                 \t\t\t\t<MediaType>{MEDIA_TYPE_AUDIO}</MediaType>\n\
                 \t\t\t\t<Index>{t_idx}</Index>\n\
                 \t\t\t</TransitionItems>\n\
                 \t\t</ClipTrack>\n\
                 \t\t<AudioTrack Version=\"12\">\n\
                 \t\t\t<ComponentOwner Version=\"1\">\n\
                 \t\t\t\t<Components ObjectRef=\"{track_chain}\" />\n\
                 \t\t\t</ComponentOwner>\n\
                 \t\t\t<Panner ObjectRef=\"{panner_id}\" />\n\
                 \t\t\t<NextPannerID>4294967279</NextPannerID>\n\
                 \t\t\t<ID>{audio_track_guid}</ID>\n\
                 \t\t</AudioTrack>\n\
                 \t</AudioClipTrack>\n"
            );
        }

        // Master AudioMixTrack + DefaultPanProcessor + AudioTrackInlet
        let mix_chain_id = self.emit_track_audio_chain(audio_rate_ticks);
        let default_panner_id = self.alloc_id();
        let _ = write!(
            self.nodes,
            "\t<DefaultPanProcessor ObjectID=\"{default_panner_id}\" ClassID=\"33a94282-ee2c-11d5-abc4-c1cd7f9e3c10\" Version=\"2\">\n\
             \t\t<PanProcessor Version=\"3\">\n\
             \t\t\t<AudioComponent Version=\"3\">\n\
             \t\t\t\t<Component Version=\"7\">\n\
             \t\t\t\t\t<ID>4294967280</ID>\n\
             \t\t\t\t</Component>\n\
             \t\t\t\t<AudioChannelLayout>[{{\"channellabel\":100}},{{\"channellabel\":101}}]</AudioChannelLayout>\n\
             \t\t\t\t<AudioComponentType>0</AudioComponentType>\n\
             \t\t\t\t<FrameRate>{audio_rate_ticks}</FrameRate>\n\
             \t\t\t\t<ChannelType>1</ChannelType>\n\
             \t\t\t</AudioComponent>\n\
             \t\t</PanProcessor>\n\
             \t\t<DefaultPannerOutputChannelType>1</DefaultPannerOutputChannelType>\n\
             \t\t<DefaultPannerInputChannelType>1</DefaultPannerInputChannelType>\n\
             \t</DefaultPanProcessor>\n"
        );

        let inlet_id = self.alloc_id();
        let mut inlet_sources = String::new();
        for (i, uid) in audio_track_uids.iter().enumerate() {
            let _ = writeln!(
                inlet_sources,
                "\t\t\t<Source Index=\"{i}\" ObjectURef=\"{uid}\" />"
            );
        }
        let _ = write!(
            self.nodes,
            "\t<AudioTrackInlet ObjectID=\"{inlet_id}\" ClassID=\"be3af080-e8c6-11d5-abc4-a1c6d5dee670\" Version=\"4\">\n\
             \t\t<Sources Version=\"1\">\n\
             {inlet_sources}\
             \t\t</Sources>\n\
             \t\t<AudioChannelLayout>[{{\"channellabel\":0}}]</AudioChannelLayout>\n\
             \t\t<ChannelType>0</ChannelType>\n\
             \t</AudioTrackInlet>\n"
        );

        let mix_track_id = self.alloc_id();
        let mix_guid = self.alloc_uid();
        let _ = write!(
            self.nodes,
            "\t<AudioMixTrack ObjectID=\"{mix_track_id}\" ClassID=\"4b1d8400-e89e-11d5-abc4-a1a13b1e80a0\" Version=\"4\">\n\
             \t\t<AudioTrack Version=\"12\">\n\
             \t\t\t<ComponentOwner Version=\"1\">\n\
             \t\t\t\t<Components ObjectRef=\"{mix_chain_id}\" />\n\
             \t\t\t</ComponentOwner>\n\
             \t\t\t<Panner ObjectRef=\"{default_panner_id}\" />\n\
             \t\t\t<SubType>3</SubType>\n\
             \t\t\t<NextPannerID>4294967279</NextPannerID>\n\
             \t\t\t<ID>{mix_guid}</ID>\n\
             \t\t\t<Assign>0</Assign>\n\
             \t\t</AudioTrack>\n\
             \t\t<Track Version=\"4\">\n\
             \t\t\t<MediaType>{MEDIA_TYPE_AUDIO}</MediaType>\n\
             \t\t\t<ID>1</ID>\n\
             \t\t\t<Index>0</Index>\n\
             \t\t</Track>\n\
             \t\t<Inlet ObjectRef=\"{inlet_id}\" />\n\
             \t</AudioMixTrack>\n"
        );

        let atg_id = self.alloc_id();
        let atg_guid = self.alloc_uid();
        let mut a_track_refs = String::new();
        for (i, uid) in audio_track_uids.iter().enumerate() {
            let _ = writeln!(a_track_refs, "\t\t\t\t<Track Index=\"{i}\" ObjectURef=\"{uid}\" />");
        }
        let next_a_track_id = audio_track_uids.len() + 2;
        let _ = write!(
            self.nodes,
            "\t<AudioTrackGroup ObjectID=\"{atg_id}\" ClassID=\"9b9238b9-53a8-4cc3-b03f-b36246d052e6\" Version=\"6\">\n\
             \t\t<TrackGroup Version=\"1\">\n\
             \t\t\t<Tracks Version=\"1\">\n\
             {a_track_refs}\
             \t\t\t</Tracks>\n\
             \t\t\t<NextTrackID>{next_a_track_id}</NextTrackID>\n\
             \t\t\t<FrameRate>{audio_rate_ticks}</FrameRate>\n\
             \t\t</TrackGroup>\n\
             \t\t<MasterTrack ObjectRef=\"{mix_track_id}\" />\n\
             \t\t<AutomationSafeFlags>0</AutomationSafeFlags>\n\
             \t\t<ID>{atg_guid}</ID>\n\
             \t\t<NumAdaptiveChannels>2</NumAdaptiveChannels>\n\
             \t</AudioTrackGroup>\n"
        );

        // DataTrackGroup (with native Premiere Captions track when subtitles are attached)
        let dtg_id = self.alloc_id();
        if seq.captions.is_empty() {
            let _ = write!(
                self.nodes,
                "\t<DataTrackGroup ObjectID=\"{dtg_id}\" ClassID=\"b714b71d-6838-48dd-9b77-db19088ced7e\" Version=\"1\">\n\
                 \t\t<TrackGroup Version=\"1\">\n\
                 \t\t\t<NextTrackID>1</NextTrackID>\n\
                 \t\t\t<FrameRate>{seq_frame_ticks}</FrameRate>\n\
                 \t\t</TrackGroup>\n\
                 \t</DataTrackGroup>\n"
            );
        } else {
            let caption_track_uid = self.emit_caption_track(&seq.captions, seq_fps);
            let _ = write!(
                self.nodes,
                "\t<DataTrackGroup ObjectID=\"{dtg_id}\" ClassID=\"b714b71d-6838-48dd-9b77-db19088ced7e\" Version=\"1\">\n\
                 \t\t<TrackGroup Version=\"1\">\n\
                 \t\t\t<Tracks Version=\"1\">\n\
                 \t\t\t\t<Track Index=\"0\" ObjectURef=\"{caption_track_uid}\" />\n\
                 \t\t\t</Tracks>\n\
                 \t\t\t<NextTrackID>2</NextTrackID>\n\
                 \t\t\t<FrameRate>{seq_frame_ticks}</FrameRate>\n\
                 \t\t</TrackGroup>\n\
                 \t</DataTrackGroup>\n"
            );
        }

        // Links
        let mut link_ids: Vec<u32> = Vec::new();
        for lg in &seq.links {
            let resolved: Vec<u32> = lg
                .clip_xml_ids
                .iter()
                .filter_map(|id| xml_id_to_track_item_id.get(id).copied())
                .collect();
            if resolved.len() >= 2 {
                let lid = self.alloc_id();
                let mut items = String::new();
                for (i, tid) in resolved.iter().enumerate() {
                    let _ = writeln!(
                        items,
                        "\t\t\t\t<TrackItem Index=\"{i}\" ObjectRef=\"{tid}\" />"
                    );
                }
                let _ = write!(
                    self.nodes,
                    "\t<Link ObjectID=\"{lid}\" ClassID=\"149d4ea5-a7d4-4b34-9bb7-16d783904bf2\" Version=\"1\">\n\
                     \t\t<TrackItemGroup Version=\"1\">\n\
                     \t\t\t<TrackItems Version=\"1\">\n\
                     {items}\
                     \t\t\t</TrackItems>\n\
                     \t\t</TrackItemGroup>\n\
                     \t</Link>\n"
                );
                link_ids.push(lid);
            }
        }

        let links_xml = if link_ids.is_empty() {
            String::new()
        } else {
            let mut inner = String::new();
            for (i, lid) in link_ids.iter().enumerate() {
                let _ = writeln!(inner, "\t\t\t\t\t<Link Index=\"{i}\" ObjectRef=\"{lid}\" />");
            }
            format!("\t\t\t\t<Links Version=\"1\">\n{inner}\t\t\t\t</Links>\n")
        };

        // Sequence node itself
        let _ = write!(
            self.nodes,
            "\t<Sequence ObjectUID=\"{seq_uid}\" ClassID=\"6a15d903-8739-11d5-af2d-9b7855ad8974\" Version=\"12\">\n\
             \t\t<Node Version=\"1\">\n\
             \t\t\t<Properties Version=\"1\">\n\
             \t\t\t\t<MZ.Sequence.AudioTimeDisplayFormat>200</MZ.Sequence.AudioTimeDisplayFormat>\n\
             \t\t\t\t<MZ.Sequence.VideoTimeDisplayFormat>{vdf}</MZ.Sequence.VideoTimeDisplayFormat>\n\
             \t\t\t\t<MZ.Sequence.EditingModeGUID>{EDITING_MODE_CUSTOM}</MZ.Sequence.EditingModeGUID>\n\
             \t\t\t\t<MZ.Sequence.PreviewUseMaxBitDepth>false</MZ.Sequence.PreviewUseMaxBitDepth>\n\
             \t\t\t\t<MZ.Sequence.PreviewRenderingPresetPath>EncoderPresets/SequencePreview/{EDITING_MODE_CUSTOM}/QuickTime.epr</MZ.Sequence.PreviewRenderingPresetPath>\n\
             \t\t\t\t<MZ.Sequence.PreviewRenderingPresetCodec>1919706400</MZ.Sequence.PreviewRenderingPresetCodec>\n\
             \t\t\t\t<MZ.Sequence.PreviewRenderingClassID>1061109567</MZ.Sequence.PreviewRenderingClassID>\n\
             \t\t\t\t<MZ.Sequence.PreviewFrameSizeWidth>{w}</MZ.Sequence.PreviewFrameSizeWidth>\n\
             \t\t\t\t<MZ.Sequence.PreviewFrameSizeHeight>{h}</MZ.Sequence.PreviewFrameSizeHeight>\n\
             \t\t\t\t<MZ.ZeroPoint>{zero_point}</MZ.ZeroPoint>\n\
             \t\t\t</Properties>\n\
             \t\t</Node>\n\
             \t\t<PersistentGroupContainer Version=\"1\">\n\
             \t\t\t<LinkContainer Version=\"1\">\n\
             {links_xml}\
             \t\t\t</LinkContainer>\n\
             \t\t</PersistentGroupContainer>\n\
             \t\t<TrackGroups Version=\"1\">\n\
             \t\t\t<TrackGroup Version=\"1\" Index=\"0\">\n\
             \t\t\t\t<First>{MEDIA_TYPE_VIDEO}</First>\n\
             \t\t\t\t<Second ObjectRef=\"{vtg_id}\" />\n\
             \t\t\t</TrackGroup>\n\
             \t\t\t<TrackGroup Version=\"1\" Index=\"1\">\n\
             \t\t\t\t<First>{MEDIA_TYPE_AUDIO}</First>\n\
             \t\t\t\t<Second ObjectRef=\"{atg_id}\" />\n\
             \t\t\t</TrackGroup>\n\
             \t\t\t<TrackGroup Version=\"1\" Index=\"2\">\n\
             \t\t\t\t<First>{MEDIA_TYPE_DATA}</First>\n\
             \t\t\t\t<Second ObjectRef=\"{dtg_id}\" />\n\
             \t\t\t</TrackGroup>\n\
             \t\t</TrackGroups>\n\
             \t\t<PreviewFormatIdentifier>{preview_guid}</PreviewFormatIdentifier>\n\
             \t\t<Name>{seq_name}</Name>\n\
             \t\t<ID>{seq_num_id}</ID>\n\
             \t</Sequence>\n",
            w = seq.width,
            h = seq.height
        );

        // Sequence's Project Panel representation (VideoSequenceSource + AudioSequenceSource + MasterClip + ClipProjectItem)
        let vss_id = self.alloc_id();
        let ass_id = self.alloc_id();
        let seq_markers_id = self.emit_markers(&seq.markers, seq_fps);
        let seq_vc_id = self.alloc_id();
        let seq_vc_guid = self.alloc_uid();
        let seq_ac_id = self.alloc_id();
        let seq_ac_guid = self.alloc_uid();
        let seq_sec0 = self.alloc_id();
        let seq_sec1 = self.alloc_id();
        let seq_log_id = self.alloc_id();
        let seq_ac_chain = self.emit_empty_audio_component_chain();
        let seq_ccs0 = self.alloc_id();
        let seq_ccs1 = self.alloc_id();
        let seq_ccvs = self.alloc_id();
        let seq_ccgvs = self.alloc_id();
        let seq_mc_uid = self.alloc_uid();
        let seq_cpi_uid = self.alloc_uid();

        let _ = write!(
            self.nodes,
            "\t<VideoSequenceSource ObjectID=\"{vss_id}\" ClassID=\"4752dfa9-7a7e-4a3b-a25b-cafde1a8d036\" Version=\"3\">\n\
             \t\t<SequenceSource Version=\"4\">\n\
             \t\t\t<Content Version=\"10\">\n\
             \t\t\t\t<ProxyEnabled>false</ProxyEnabled>\n\
             \t\t\t</Content>\n\
             \t\t\t<Sequence ObjectURef=\"{seq_uid}\" />\n\
             \t\t</SequenceSource>\n\
             \t\t<OriginalDuration>{seq_dur_ticks}</OriginalDuration>\n\
             \t</VideoSequenceSource>\n\
             \t<AudioSequenceSource ObjectID=\"{ass_id}\" ClassID=\"e8d4cc83-38cb-491f-9d94-e5f7e3b205ee\" Version=\"7\">\n\
             \t\t<SequenceSource Version=\"4\">\n\
             \t\t\t<Content Version=\"10\">\n\
             \t\t\t\t<ProxyEnabled>false</ProxyEnabled>\n\
             \t\t\t</Content>\n\
             \t\t\t<Sequence ObjectURef=\"{seq_uid}\" />\n\
             \t\t</SequenceSource>\n\
             \t\t<OriginalDuration>{seq_dur_ticks}</OriginalDuration>\n\
             \t</AudioSequenceSource>\n\
             \t<VideoClip ObjectID=\"{seq_vc_id}\" ClassID=\"9308dbef-2440-4acb-9ab2-953b9a4e82ec\" Version=\"11\">\n\
             \t\t<Clip Version=\"19\">\n\
             \t\t\t<MarkerOwner Version=\"1\">\n\
             \t\t\t\t<Markers ObjectRef=\"{seq_markers_id}\" />\n\
             \t\t\t</MarkerOwner>\n\
             \t\t\t<Source ObjectRef=\"{vss_id}\" />\n\
             \t\t\t<ClipID>{seq_vc_guid}</ClipID>\n\
             \t\t\t<FrameRate>{seq_frame_ticks}</FrameRate>\n\
             \t\t</Clip>\n\
             \t\t<PosterFrame>0</PosterFrame>\n\
             \t</VideoClip>\n\
             \t<SecondaryContent ObjectID=\"{seq_sec0}\" ClassID=\"f9d004b5-cb04-4e2f-af6f-64fadc2c4be9\" Version=\"1\">\n\
             \t\t<Content ObjectRef=\"{ass_id}\" />\n\
             \t\t<ChannelIndex>0</ChannelIndex>\n\
             \t</SecondaryContent>\n\
             \t<SecondaryContent ObjectID=\"{seq_sec1}\" ClassID=\"f9d004b5-cb04-4e2f-af6f-64fadc2c4be9\" Version=\"1\">\n\
             \t\t<Content ObjectRef=\"{ass_id}\" />\n\
             \t\t<ChannelIndex>1</ChannelIndex>\n\
             \t</SecondaryContent>\n\
             \t<AudioClip ObjectID=\"{seq_ac_id}\" ClassID=\"b8830d03-de02-41ee-84ec-fe566dc70cd9\" Version=\"8\">\n\
             \t\t<Clip Version=\"19\">\n\
             \t\t\t<MarkerOwner Version=\"1\">\n\
             \t\t\t\t<Markers ObjectRef=\"{seq_markers_id}\" />\n\
             \t\t\t</MarkerOwner>\n\
             \t\t\t<Source ObjectRef=\"{ass_id}\" />\n\
             \t\t\t<ClipID>{seq_ac_guid}</ClipID>\n\
             \t\t\t<FrameRate>{audio_rate_ticks}</FrameRate>\n\
             \t\t</Clip>\n\
             \t\t<SecondaryContents Version=\"1\">\n\
             \t\t\t<SecondaryContentItem Index=\"0\" ObjectRef=\"{seq_sec0}\" />\n\
             \t\t\t<SecondaryContentItem Index=\"1\" ObjectRef=\"{seq_sec1}\" />\n\
             \t\t</SecondaryContents>\n\
             \t\t<AudioChannelLayout>[{{\"channellabel\":100}},{{\"channellabel\":101}}]</AudioChannelLayout>\n\
             \t</AudioClip>\n\
             \t<ClipLoggingInfo ObjectID=\"{seq_log_id}\" ClassID=\"77ab7fdd-dcdf-465d-9906-7a330ca1e738\" Version=\"10\">\n\
             \t\t<TimecodeFormat>{vdf}</TimecodeFormat>\n\
             \t\t<MediaOutPoint>{seq_dur_ticks}</MediaOutPoint>\n\
             \t\t<ClipName>{seq_name}</ClipName>\n\
             \t\t<MediaFrameRate>{seq_frame_ticks}</MediaFrameRate>\n\
             \t\t<MediaInPoint>0</MediaInPoint>\n\
             \t</ClipLoggingInfo>\n\
             \t<ClipChannelSerializer ObjectID=\"{seq_ccs0}\" ClassID=\"5c89aa7a-89a6-4483-becd-f2b1def42316\" Version=\"1\">\n\
             \t\t<SourceClipIndex>0</SourceClipIndex>\n\
             \t\t<mSourceChannelIndex>0</mSourceChannelIndex>\n\
             \t</ClipChannelSerializer>\n\
             \t<ClipChannelSerializer ObjectID=\"{seq_ccs1}\" ClassID=\"5c89aa7a-89a6-4483-becd-f2b1def42316\" Version=\"1\">\n\
             \t\t<SourceClipIndex>0</SourceClipIndex>\n\
             \t\t<mSourceChannelIndex>1</mSourceChannelIndex>\n\
             \t</ClipChannelSerializer>\n\
             \t<ClipChannelVectorSerializer ObjectID=\"{seq_ccvs}\" ClassID=\"333d203b-3a53-4195-8894-fc7523ff3dc7\" Version=\"1\">\n\
             \t\t<ClipChannels Version=\"1\">\n\
             \t\t\t<ClipChannelItem Index=\"0\" ObjectRef=\"{seq_ccs0}\" />\n\
             \t\t\t<ClipChannelItem Index=\"1\" ObjectRef=\"{seq_ccs1}\" />\n\
             \t\t</ClipChannels>\n\
             \t\t<ChannelType>1</ChannelType>\n\
             \t</ClipChannelVectorSerializer>\n\
             \t<ClipChannelGroupVectorSerializer ObjectID=\"{seq_ccgvs}\" ClassID=\"a3127a8c-95d4-456e-a7f5-171b3f922426\" Version=\"1\">\n\
             \t\t<ClipChannelVectors Version=\"1\">\n\
             \t\t\t<ClipChannelVectorItem Index=\"0\" ObjectRef=\"{seq_ccvs}\" />\n\
             \t\t</ClipChannelVectors>\n\
             \t</ClipChannelGroupVectorSerializer>\n\
             \t<MasterClip ObjectUID=\"{seq_mc_uid}\" ClassID=\"fb11c33a-b0a9-4465-aa94-b6d5db2628cf\" Version=\"12\">\n\
             \t\t<LoggingInfo ObjectRef=\"{seq_log_id}\" />\n\
             \t\t<AudioComponentChains Version=\"1\">\n\
             \t\t\t<AudioComponentChain Index=\"0\" ObjectRef=\"{seq_ac_chain}\" />\n\
             \t\t</AudioComponentChains>\n\
             \t\t<Clips Version=\"1\">\n\
             \t\t\t<Clip Index=\"0\" ObjectRef=\"{seq_vc_id}\" />\n\
             \t\t\t<Clip Index=\"1\" ObjectRef=\"{seq_ac_id}\" />\n\
             \t\t</Clips>\n\
             \t\t<AudioClipChannelGroups ObjectRef=\"{seq_ccgvs}\" />\n\
             \t\t<Name>{seq_name}</Name>\n\
             \t\t<MasterClipChangeVersion>1</MasterClipChangeVersion>\n\
             \t</MasterClip>\n\
             \t<ClipProjectItem ObjectUID=\"{seq_cpi_uid}\" ClassID=\"cb4e0ed7-aca1-4171-8525-e3658dec06dd\" Version=\"1\">\n\
             \t\t<ProjectItem Version=\"1\">\n\
             \t\t\t<Node Version=\"1\">\n\
             \t\t\t\t<Properties Version=\"1\">\n\
             \t\t\t\t\t<project.icon.view.grid.order>{grid_order}</project.icon.view.grid.order>\n\
             \t\t\t\t\t<Column.PropertyText.Label>BE.Prefs.LabelColors.5</Column.PropertyText.Label>\n\
             \t\t\t\t</Properties>\n\
             \t\t\t</Node>\n\
             \t\t\t<Name>{seq_name}</Name>\n\
             \t\t</ProjectItem>\n\
             \t\t<MasterClip ObjectURef=\"{seq_mc_uid}\" />\n\
             \t</ClipProjectItem>\n"
        );

        SequenceHandles {
            master_clip_uid: seq_mc_uid,
            clip_project_item_uid: seq_cpi_uid,
            video_source_id: vss_id,
            audio_source_id: ass_id,
            markers_id: seq_markers_id,
            frame_rate: seq_fps,
            audio_sample_rate: seq.audio_sample_rate,
            width: seq.width,
            height: seq.height,
        }
    }

    fn emit_time_remapping(&mut self, keyframes: &[TimeRemapKeyframe]) -> u32 {
        let tcp_id = self.alloc_id();
        let tr_id = self.alloc_id();

        let mut max_src = 0.0f64;
        let mut kf_str = String::new();
        for kf in keyframes {
            let s = kf.source_secs.max(0.0);
            if s > max_src {
                max_src = s;
            }
            let _ = write!(kf_str, "{},{s:.16},6,0,0,0,0,0;", kf.clip_ticks);
        }
        let upper_bound = (max_src * 2.0).ceil().max(20.0) as i64;
        let cur_val = keyframes.first().map(|k| k.source_secs.max(0.0)).unwrap_or(0.0);

        let _ = write!(
            self.nodes,
            "\t<TimeComponentParam ObjectID=\"{tcp_id}\" ClassID=\"278ae1f9-ab7b-4dff-a53c-21029a399a9d\" Version=\"9\">\n\
             \t\t<Name>Speed</Name>\n\
             \t\t<LowerBound>0</LowerBound>\n\
             \t\t<UpperBound>{upper_bound}</UpperBound>\n\
             \t\t<StartKeyframe>{DEFAULT_KEYFRAME_TIME},0.000000000000000000000000,0,0,0,0,0,0</StartKeyframe>\n\
             \t\t<Keyframes>{kf_str}</Keyframes>\n\
             \t\t<CurrentValue>{cur_val:.16}</CurrentValue>\n\
             \t\t<ParameterID>-1</ParameterID>\n\
             \t</TimeComponentParam>\n\
             \t<TimeRemapping ObjectID=\"{tr_id}\" ClassID=\"ace5148e-9c9b-40ed-9f82-64cb67308464\" Version=\"2\">\n\
             \t\t<Keyframes ObjectRef=\"{tcp_id}\" />\n\
             \t</TimeRemapping>\n"
        );
        tr_id
    }

    fn emit_bin(
        &mut self,
        bin: &BinIr,
        media_handles: &HashMap<String, MediaHandles>,
        seq_cpi_uids: &HashMap<String, String>,
        placed_items: &mut HashSet<String>,
        grid_order: usize,
    ) -> String {
        let bin_uid = self.alloc_uid();
        let mut child_uids: Vec<String> = Vec::new();

        for (i, cb) in bin.child_bins.iter().enumerate() {
            let cuid = self.emit_bin(cb, media_handles, seq_cpi_uids, placed_items, i);
            child_uids.push(cuid);
        }
        for mid in &bin.media_ids {
            if let Some(mh) = media_handles.get(mid)
                && placed_items.insert(mh.clip_project_item_uid.clone()) {
                    child_uids.push(mh.clip_project_item_uid.clone());
                }
        }
        for sid in &bin.sequence_ids {
            if let Some(suid) = seq_cpi_uids.get(sid)
                && placed_items.insert(suid.clone()) {
                    child_uids.push(suid.clone());
                }
        }

        let mut items_xml = String::new();
        for (i, uid) in child_uids.iter().enumerate() {
            let _ = writeln!(
                items_xml,
                "\t\t\t\t<Item Index=\"{i}\" ObjectURef=\"{uid}\" />"
            );
        }
        let bin_name = escape_xml(&bin.name);
        let _ = write!(
            self.nodes,
            "\t<BinProjectItem ObjectUID=\"{bin_uid}\" ClassID=\"dbfd6653-24da-480e-a35e-ba45e9504e4b\" Version=\"1\">\n\
             \t\t<ProjectItem Version=\"1\">\n\
             \t\t\t<Node Version=\"1\">\n\
             \t\t\t\t<Properties Version=\"1\">\n\
             \t\t\t\t\t<project.icon.view.grid.order>{grid_order}</project.icon.view.grid.order>\n\
             \t\t\t\t\t<Column.PropertyText.Label>BE.Prefs.LabelColors.7</Column.PropertyText.Label>\n\
             \t\t\t\t</Properties>\n\
             \t\t\t</Node>\n\
             \t\t\t<Name>{bin_name}</Name>\n\
             \t\t</ProjectItem>\n\
             \t\t<ProjectItemContainer Version=\"1\">\n\
             \t\t\t<Items Version=\"1\">\n\
             {items_xml}\
             \t\t\t</Items>\n\
             \t\t</ProjectItemContainer>\n\
             \t</BinProjectItem>\n"
        );
        bin_uid
    }
}

pub fn emit_prproj(project: &ProjectIr, opts: &EmitOptions<'_>) -> Result<EmittedProject> {
    let mut b = Builder::new();

    // 1. Emit all Media assets + their MasterClips & ClipProjectItems
    let mut media_handles: HashMap<String, MediaHandles> = HashMap::new();
    for (idx, asset) in project.media.iter().enumerate() {
        let mh = b.emit_media_asset(asset, opts.output_dir, idx);
        media_handles.insert(asset.id.clone(), mh);
    }

    // 1b. Lazily emit synthetic Adjustment Layer asset if any sequence uses Adjustment Clips
    let has_adj_layer = project.sequences.iter().any(|s| {
        s.video_tracks
            .iter()
            .any(|vt| vt.clips.iter().any(|c| c.is_adjustment_layer))
    });
    let adj_layer_handle = if has_adj_layer {
        let (fps, w, h) = project
            .sequences
            .first()
            .map(|s| (s.frame_rate, s.width, s.height))
            .unwrap_or((FrameRate::default(), 1920, 1080));
        Some(b.emit_adjustment_layer_asset(fps, w, h, project.media.len()))
    } else {
        None
    };

    // 2. Emit all Sequences in dependency order (nested sequences before parent sequences)
    let ordered_seq_indices = topo_sort_sequences(&project.sequences);
    let mut seq_handles: HashMap<String, SequenceHandles> = HashMap::new();
    let mut seq_cpi_uids: HashMap<String, String> = HashMap::new();
    for (grid_idx, seq_idx) in ordered_seq_indices.into_iter().enumerate() {
        let seq = &project.sequences[seq_idx];
        let sh = b.emit_sequence(
            seq,
            &media_handles,
            &seq_handles,
            adj_layer_handle.as_ref(),
            grid_idx,
        );
        seq_cpi_uids.insert(seq.id.clone(), sh.clip_project_item_uid.clone());
        seq_handles.insert(seq.id.clone(), sh);
    }
    // Preserve original project sequence order for Root Bin listing (main timeline first)
    let seq_cpi_order: Vec<String> = project
        .sequences
        .iter()
        .filter_map(|s| seq_cpi_uids.get(&s.id).cloned())
        .collect();

    // 3. Emit Bins & build Root Bin items list
    let mut placed_items: HashSet<String> = HashSet::new();
    let mut root_item_uids: Vec<String> = Vec::new();

    for (idx, bin) in project.bins.iter().enumerate() {
        let buid = b.emit_bin(bin, &media_handles, &seq_cpi_uids, &mut placed_items, idx);
        root_item_uids.push(buid);
    }

    // Place any sequences not inside a bin directly in Root Bin (first so they're easy to spot!)
    for suid in seq_cpi_order {
        if placed_items.insert(suid.clone()) {
            root_item_uids.push(suid);
        }
    }

    // Place synthetic Adjustment Layer in Root Bin if created
    if let Some(ref ah) = adj_layer_handle
        && placed_items.insert(ah.clip_project_item_uid.clone())
    {
        root_item_uids.push(ah.clip_project_item_uid.clone());
    }

    // Place any media not inside a bin directly in Root Bin
    for asset in &project.media {
        if let Some(mh) = media_handles.get(&asset.id)
            && placed_items.insert(mh.clip_project_item_uid.clone()) {
                root_item_uids.push(mh.clip_project_item_uid.clone());
            }
    }

    let mut root_bin_items = String::new();
    for (i, uid) in root_item_uids.iter().enumerate() {
        let _ = writeln!(
            root_bin_items,
            "\t\t\t\t<Item Index=\"{i}\" ObjectURef=\"{uid}\" />"
        );
    }

    let project_guid = b.alloc_uid();
    let root_bin_uid = b.alloc_uid();

    let xml = BASE_TEMPLATE
        .replace("{{PROJECT_VERSION}}", &opts.project_version.to_string())
        .replace("{{PROJECT_GUID}}", &project_guid)
        .replace("{{ROOT_BIN_UID}}", &root_bin_uid)
        .replace("{{ROOT_BIN_ITEMS}}", &root_bin_items)
        .replace("{{DYNAMIC_NODES}}", &b.nodes);

    // 4. Mandatory Graph Integrity Validation before compression!
    let validation = validate_prproj_xml(&xml)?;

    // 5. GZip compress into standard `.prproj` binary
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(xml.as_bytes())?;
    let gzipped = encoder.finish()?;

    Ok(EmittedProject {
        xml,
        gzipped,
        validation,
    })
}

/// Resolves the track-level stereo pan value (`-1.0..=1.0`) for an audio track and produces a
/// warning whenever per-clip pan data cannot be represented cleanly at clip level.
///
/// - If all clips on the track are centered (`|pan| <= 1e-4`), returns `(0.0, None)`.
/// - If all clips on the track share the same non-zero pan value, applies that pan to the track
///   panner and emits an `AUDIO_PAN_TRACK_LEVEL` warning.
/// - If clips on the same track have differing pan values (for example Center + Left + Right),
///   keeps the track centered (`0.0`) so unrelated clips are not mis-panned and emits an
///   `AUDIO_PAN_MIXED_CLIPS` warning.
pub fn resolve_audio_track_pan(
    seq_name: &str,
    track_index: usize,
    track: &AudioTrackIr,
) -> (f64, Option<ConversionWarning>) {
    let any_panned = track.clips.iter().any(|c| c.pan.abs() > 1e-4);
    if !any_panned {
        return (0.0, None);
    }

    let first_pan = track.clips[0].pan;
    let all_uniform = track
        .clips
        .iter()
        .all(|c| (c.pan - first_pan).abs() <= 1e-3);

    if all_uniform {
        (
            first_pan,
            Some(ConversionWarning {
                code: "AUDIO_PAN_TRACK_LEVEL".to_string(),
                message: format!(
                    "Sequence '{}' track A{}: clip pan ({:+.2}) was applied at the track panner level.",
                    seq_name,
                    track_index + 1,
                    first_pan
                ),
            }),
        )
    } else {
        let min_pan = track
            .clips
            .iter()
            .map(|c| c.pan)
            .fold(f64::INFINITY, f64::min);
        let max_pan = track
            .clips
            .iter()
            .map(|c| c.pan)
            .fold(f64::NEG_INFINITY, f64::max);
        (
            0.0,
            Some(ConversionWarning {
                code: "AUDIO_PAN_MIXED_CLIPS".to_string(),
                message: format!(
                    "Sequence '{}' track A{} has clips with mixed pan values ({:+.2} to {:+.2}). Track pan was kept centered (0.00) to avoid shifting other clips; adjust per-clip pan in Premiere.",
                    seq_name,
                    track_index + 1,
                    min_pan,
                    max_pan
                ),
            }),
        )
    }
}

fn topo_sort_sequences(sequences: &[SequenceIr]) -> Vec<usize> {
    let id_to_idx: HashMap<&str, usize> = sequences
        .iter()
        .enumerate()
        .map(|(i, s)| (s.id.as_str(), i))
        .collect();
    let mut visited = vec![false; sequences.len()];
    let mut visiting = vec![false; sequences.len()];
    let mut order = Vec::with_capacity(sequences.len());

    fn dfs(
        idx: usize,
        sequences: &[SequenceIr],
        id_to_idx: &HashMap<&str, usize>,
        visited: &mut [bool],
        visiting: &mut [bool],
        order: &mut Vec<usize>,
    ) {
        if visited[idx] || visiting[idx] {
            return;
        }
        visiting[idx] = true;
        let seq = &sequences[idx];
        for vt in &seq.video_tracks {
            for clip in &vt.clips {
                if let Some(ref ns_id) = clip.nested_sequence_id
                    && let Some(&dep_idx) = id_to_idx.get(ns_id.as_str())
                {
                    dfs(dep_idx, sequences, id_to_idx, visited, visiting, order);
                }
            }
        }
        for at in &seq.audio_tracks {
            for clip in &at.clips {
                if let Some(ref ns_id) = clip.nested_sequence_id
                    && let Some(&dep_idx) = id_to_idx.get(ns_id.as_str())
                {
                    dfs(dep_idx, sequences, id_to_idx, visited, visiting, order);
                }
            }
        }
        visiting[idx] = false;
        visited[idx] = true;
        order.push(idx);
    }

    for i in 0..sequences.len() {
        dfs(i, sequences, &id_to_idx, &mut visited, &mut visiting, &mut order);
    }
    order
}

fn format_scalar_keyframes_tags(keyframes: &[ScalarKeyframe], clip_fps: FrameRate) -> String {
    if keyframes.is_empty() {
        return String::new();
    }
    let mut kfs = String::new();
    for kf in keyframes {
        let ticks = clip_fps.frames_to_ticks(kf.frame);
        if kf.ease {
            let _ = write!(
                kfs,
                "{ticks},{:.6},5,0,0,0.33333333333333331,0,0.33333333333333331;",
                kf.value
            );
        } else {
            let _ = write!(
                kfs,
                "{ticks},{:.6},0,0,0,0.16666700000000001,0,0.16666700000000001;",
                kf.value
            );
        }
    }
    format!("\t\t<IsTimeVarying>true</IsTimeVarying>\n\t\t<Keyframes>{kfs}</Keyframes>\n")
}

fn format_point_keyframes_tags(keyframes: &[PointKeyframe], clip_fps: FrameRate) -> String {
    if keyframes.is_empty() {
        return String::new();
    }
    let mut kfs = String::new();
    for kf in keyframes {
        let ticks = clip_fps.frames_to_ticks(kf.frame);
        let x = 0.5 + kf.x;
        let y = 0.5 + kf.y;
        if kf.ease {
            let _ = write!(
                kfs,
                "{ticks},{x:.10}:{y:.10},5,0,0,0.33333333333333331,0,0.33333333333333331,5,4,0,0,0,0;"
            );
        } else {
            let _ = write!(kfs, "{ticks},{x:.10}:{y:.10},0,0,0,0,0,0,5,4,0,0,0,0;");
        }
    }
    format!("\t\t<IsTimeVarying>true</IsTimeVarying>\n\t\t<Keyframes>{kfs}</Keyframes>\n")
}

fn map_premiere_blend_mode(mode: Option<&str>) -> (u32, u32) {
    let Some(m) = mode else {
        return (18, 0);
    };
    let clean: String = m
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    match clean.as_str() {
        "dissolve" => (6, 1),
        "darken" => (4, 3),
        "multiply" => (17, 4),
        "colorburn" => (2, 5),
        "linearburn" => (13, 6),
        "darkercolor" => (5, 7),
        "lighten" => (12, 9),
        "screen" => (22, 10),
        "colordodge" => (3, 11),
        "add" | "lineardodge" => (14, 12),
        "lightercolor" => (11, 13),
        "overlay" => (19, 15),
        "softlight" => (23, 16),
        "hardlight" => (9, 17),
        "vividlight" => (24, 18),
        "linearlight" => (15, 19),
        "pinlight" => (20, 20),
        "hardmix" => (8, 21),
        "difference" => (7, 23),
        "exclusion" => (10, 24),
        "subtract" => (25, 25),
        "divide" => (26, 26),
        "hue" => (10, 28),
        "saturation" => (21, 29),
        "color" => (1, 30),
        "luminosity" => (16, 31),
        _ => (18, 0),
    }
}

fn b64_decode(s: &str) -> Vec<u8> {
    fn val(b: u8) -> Option<u8> {
        match b {
            b'A'..=b'Z' => Some(b - b'A'),
            b'a'..=b'z' => Some(b - b'a' + 26),
            b'0'..=b'9' => Some(b - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let mut buf = 0u32;
    let mut bits = 0u32;
    for b in s.bytes() {
        if b == b'=' {
            break;
        }
        if let Some(v) = val(b) {
            buf = (buf << 6) | (v as u32);
            bits += 6;
            if bits >= 8 {
                bits -= 8;
                out.push(((buf >> bits) & 0xff) as u8);
            }
        }
    }
    out
}

fn b64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 63) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 63) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

/// Builds Premiere Pro 2027's native `Block.FormattedTextData` binary payload and `BinaryHash`
/// (byte-exact match verified against Premiere Pro 27.0.1).
fn encode_caption_block_b64(text: &str) -> (String, String) {
    let tmpl = b64_decode(CAPTION_TEMPLATE_B64);
    let utf8 = text.as_bytes();
    let aligned = (utf8.len() + 4) & !3;
    let total = (360 + aligned) as u32;
    let mut buf = Vec::with_capacity(372 + aligned);
    buf.extend_from_slice(&tmpl[..368]);
    buf[0..4].copy_from_slice(&total.to_le_bytes());
    buf.extend_from_slice(&(utf8.len() as u32).to_le_bytes());
    buf.extend_from_slice(utf8);
    buf.resize(372 + aligned, 0);

    // Compute a deterministic 128-bit BinaryHash whose final 32 bits equal `buf.len() + 12`
    let mut h1: u64 = 0xcbf29ce484222325;
    let mut h2: u32 = 0x811c9dc5;
    for &b in &buf {
        h1 ^= b as u64;
        h1 = h1.wrapping_mul(0x100000001b3);
        h2 ^= b as u32;
        h2 = h2.wrapping_mul(0x01000193);
    }
    let b0 = (h1 >> 32) as u32;
    let b1 = ((h1 >> 16) & 0xffff) as u16;
    let b2 = (h1 & 0xffff) as u16;
    let b3 = (h2 >> 16) as u16;
    let b4 = (h2 & 0xffff) as u16;
    let size_field = (buf.len() + 12) as u32;
    let hash = format!("{b0:08x}-{b1:04x}-{b2:04x}-{b3:04x}-{b4:04x}{size_field:08x}");

    (b64_encode(&buf), hash)
}

fn audio_channel_layout_json(channels: u32) -> String {
    match channels {
        0 | 1 => r#"[{"channellabel":0}]"#.to_string(),
        2 => r#"[{"channellabel":100},{"channellabel":101}]"#.to_string(),
        n => {
            let items: Vec<String> = (0..n).map(|_| r#"{"channellabel":0}"#.to_string()).collect();
            format!("[{}]", items.join(","))
        }
    }
}

fn escape_xml(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c => out.push(c),
        }
    }
    out
}
