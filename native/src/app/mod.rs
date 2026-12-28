use crate::appearance::Section;
mod accounts;
#[cfg(target_os = "android")]
mod android_runtime;
mod animation;
mod bulk;
mod chrome;
mod explore;
mod following;
mod imports;
mod info;
mod picture;
#[cfg(target_os = "android")]
mod playback;
mod search;
mod selection;
mod settings;
#[cfg(target_os = "android")]
mod sound;
mod sources;
mod tag_menu;
mod tags;
mod trash;
mod video_overlay;
mod viewer_actions;
use makepad_widgets::makepad_platform::event::finger::DigitId;
mod welcome;
mod worker;
use crate::{
    library::{File, PageMode, PAGE_SIZE},
    masonry::Grid,
    query::{Order, Query},
    viewer::{swipe, FullscreenPull, MediaLayout, Zoom, AXIS_THRESHOLD},
};
use makepad_widgets::*;
use std::collections::{HashMap, HashSet};
use worker::{Reply, Request, Worker};

app_main!(
    App,
    font_assets: [
        "gooncave_native/resources/gallery/bricolage.ttf",
        "gooncave_native/resources/gallery/bricolage-welcome.ttf"
    ]
);

#[cfg(target_os = "linux")]
#[derive(Debug)]
struct RestartAfterUpdate;

#[cfg(target_os = "linux")]
static RESTART_AFTER_UPDATE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

pub fn run() {
    #[cfg(target_os = "linux")]
    if let Some(portal) =
        gooncave_core::flatpak_update::Portal::for_app("app.gooncave.desktop", || {
            Cx::post_action(RestartAfterUpdate)
        })
    {
        gooncave_core::app_update::register(Box::new(portal));
    }
    #[cfg(target_os = "ios")]
    {
        crate::ios_background::register();
        crate::transfers::start();
        crate::photos::start();
    }
    main();
    #[cfg(target_os = "linux")]
    if RESTART_AFTER_UPDATE.load(std::sync::atomic::Ordering::Relaxed) {
        std::process::exit(75);
    }
}

script_mod! {
    use mod.prelude.widgets.*
    use mod.widgets.*
    use mod.shader.*
    let ui_face = #(if cfg!(target_os="linux") {"Noto Sans"} else {"system-ui"})
    let regular = FontFamily{
        preferred := FontMember{system:ui_face weight:400.0}
        latin := FontMember{res:crate_resource("makepad_widgets:resources/IBMPlexSans-Text.ttf")}
    }
    let italic = FontFamily{
        preferred := FontMember{system:ui_face weight:400.0 italic:true}
        latin := FontMember{res:crate_resource("makepad_widgets:resources/IBMPlexSans-Italic.ttf")}
    }
    let medium = FontFamily{
        preferred := FontMember{system:ui_face weight:500.0}
        latin := FontMember{res:crate_resource("makepad_widgets:resources/IBMPlexSans-Text.ttf")}
    }
    let semibold = FontFamily{
        preferred := FontMember{system:ui_face weight:600.0}
        latin := FontMember{res:crate_resource("makepad_widgets:resources/IBMPlexSans-SemiBold.ttf")}
    }
    let display = FontFamily{
        latin := FontMember{res:crate_resource("self:resources/gallery/bricolage.ttf") asc:0.0 desc:0.0 weight:800.0}
    }
    let welcome_display = FontFamily{
        latin := FontMember{res:crate_resource("self:resources/gallery/bricolage-welcome.ttf") asc:0.0 desc:0.0 weight:700.0}
    }
    let AccountInput = TextInput{width:Fill height:Fill empty_text:""
        autocorrect:Disabled autocapitalize:None
        padding:Inset{left:16 right:16}
        draw_bg +: {pixel:fn(){return vec4(0.0)}}
        draw_text +: {color:#xffffff color_empty:#xa6a6a6 color_empty_focus:#xa6a6a6 text_style.font_family:regular text_style.font_size:10.5}
    }
    let GalleryBase = #(Gallery::register_widget(vm))
    let Gallery = set_type_default() do GalleryBase{
        width: Fill
        height: Fill
        account_globe_icon +: {svg:crate_resource("self:resources/gallery/Globe.svg")}
        account_plus_icon +: {svg:crate_resource("self:resources/gallery/Plus.svg")}
        account_warning_icon +: {svg:crate_resource("self:resources/gallery/TriangleAlert.svg")}
        account_minus_icon +: {svg:crate_resource("self:resources/gallery/Minus.svg")}
        account_next_icon +: {svg:crate_resource("self:resources/gallery/ChevronRight.svg")}
        settings_palette_icon +: {svg:crate_resource("self:resources/gallery/Palette.svg")}
        welcome_sun_icon +: {svg:crate_resource("self:resources/gallery/Sun.svg")}
        welcome_moon_icon +: {svg:crate_resource("self:resources/gallery/Moon.svg")}
        welcome_monitor_icon +: {svg:crate_resource("self:resources/gallery/Monitor.svg")}
        settings_keyboard_icon +: {svg:crate_resource("self:resources/gallery/Keyboard.svg")}
        settings_users_icon +: {svg:crate_resource("self:resources/gallery/UsersRound.svg")}
        settings_source_icon +: {svg:crate_resource("self:resources/gallery/ScanSearch.svg")}
        settings_blacklist_icon +: {svg:crate_resource("self:resources/gallery/EyeOff.svg")}
        settings_backup_icon +: {svg:crate_resource("self:resources/gallery/FolderSync.svg")}
        settings_extra_icon +: {svg:crate_resource("self:resources/gallery/Sparkles.svg")}
        report_logs_icon +: {svg:crate_resource("self:resources/gallery/ScrollText.svg")}
        settings_report_icon +: {svg:crate_resource("self:resources/gallery/Bug.svg")}
        extra_move_icon +: {svg:crate_resource("self:resources/gallery/MoveVertical.svg")}
        extra_pointer_icon +: {svg:crate_resource("self:resources/gallery/Pointer.svg")}
        extra_delete_photo_icon +: {svg:crate_resource("self:resources/gallery/ImageMinus.svg")}
        extra_fast_icon +: {svg:crate_resource("self:resources/gallery/FastForward.svg")}
        extra_vote_icon +: {svg:crate_resource("self:resources/gallery/ThumbsUp.svg")}
        extra_layers_icon +: {svg:crate_resource("self:resources/gallery/Layers.svg")}
        extra_columns_icon +: {svg:crate_resource("self:resources/gallery/Columns3.svg")}
        extra_stats_icon +: {svg:crate_resource("self:resources/gallery/ChartNoAxesColumn.svg")}
        extra_drive_icon +: {svg:crate_resource("self:resources/gallery/HardDrive.svg")}
        extra_upscale_icon +: {svg:crate_resource("self:resources/gallery/ImageUpscale.svg")}
        explore_filled_heart_icon +: {svg:crate_resource("self:resources/gallery/HeartFilled.svg")}
        explore_menu_surface +: {outline: instance(#x353535) pixel:fn(){
            let sdf=Sdf2d.viewport(self.pos*self.rect_size)
            sdf.box(0.5,0.5,self.rect_size.x-1.0,self.rect_size.y-1.0,9.75)
            sdf.fill_keep(self.color)
            sdf.stroke(self.outline,1.0)
            return sdf.result
        }}
        quick_none +: {radius: instance(12.0) pixel:fn(){
            let p = self.pos*self.rect_size
            let sdf = Sdf2d.viewport(p)
            let d = abs(p-self.rect_size*0.5)
            let along = min(d.x,d.y)
            sdf.box(1.0,1.0,self.rect_size.x-2.0,self.rect_size.y-2.0,self.radius)
            let dash = smoothstep(-0.3,0.3,cos(along*0.56))
            sdf.stroke(vec4(self.color.xyz,self.color.w*dash),2.0)
            return sdf.result
        }}
        explore_menu_corner +: {color:#xffc87c pixel:fn(){
            let sdf=Sdf2d.viewport(self.pos*self.rect_size)
            sdf.box(0.0,0.0,self.rect_size.x,self.rect_size.y,self.color.w)
            sdf.fill(vec4(self.color.xyz,1.0))
            return sdf.result
        }}
        explore_menu_row +: {color:#x383838 pixel:fn(){
            let sdf=Sdf2d.viewport(self.pos*self.rect_size)
            sdf.box(0.0,0.0,self.rect_size.x,self.rect_size.y,7.0)
            sdf.fill(self.color)
            return sdf.result
        }}
        explore_menu_focus +: {color:#xffffff pixel:fn(){
            let sdf=Sdf2d.viewport(self.pos*self.rect_size)
            sdf.box(1.0,1.0,self.rect_size.x-2.0,self.rect_size.y-2.0,7.0)
            sdf.stroke(self.color,2.0)
            return sdf.result
        }}
        account_heart_icon +: {svg:crate_resource("self:resources/gallery/Heart.svg")}
        account_key_icon +: {svg:crate_resource("self:resources/gallery/KeyRound.svg")}
        success_icon +: {svg:crate_resource("self:resources/gallery/CircleCheck.svg")}
        failure_icon +: {svg:crate_resource("self:resources/gallery/OctagonX.svg")}
        pending_icon +: {svg:crate_resource("self:resources/gallery/LoaderCircle.svg")}
        eye_icon +: {svg:crate_resource("self:resources/gallery/Eye.svg")}
        hidden_icon +: {svg:crate_resource("self:resources/gallery/EyeOff.svg")}
        clock_icon +: {svg:crate_resource("self:resources/gallery/Clock.svg")}
        star_icon +: {svg:crate_resource("self:resources/gallery/Star.svg")}
        tag_icon +: {svg:crate_resource("self:resources/gallery/Tag.svg")}
        tags_icon +: {svg:crate_resource("self:resources/gallery/Tags.svg")}
        all_icon +: {svg:crate_resource("self:resources/gallery/CheckCheck.svg")}
        explore_vote_up_icon +: {svg:crate_resource("self:resources/gallery/ChevronUp.svg")}
        explore_vote_up_filled_icon +: {svg:crate_resource("self:resources/gallery/ChevronUpFilled.svg")}
        explore_vote_down_icon +: {svg:crate_resource("self:resources/gallery/ChevronDown.svg")}
        explore_vote_down_filled_icon +: {svg:crate_resource("self:resources/gallery/ChevronDownFilled.svg")}
        explore_share_icon +: {svg:crate_resource("self:resources/gallery/Share2.svg")}
        more_icon +: {svg:crate_resource("self:resources/gallery/Ellipsis.svg")}
        delete_icon +: {svg:crate_resource("self:resources/gallery/Trash2.svg")}
        check_icon +: {svg:crate_resource("self:resources/gallery/Check.svg")}
        images_icon +: {svg:crate_resource("self:resources/gallery/Images.svg")}
        image_icon +: {svg:crate_resource("self:resources/gallery/Image.svg")}
        pool_play_icon +: {svg:crate_resource("self:resources/gallery/Play.svg")}
        video_icon +: {svg:crate_resource("self:resources/gallery/Video.svg")}
        explore_icon +: {svg:crate_resource("self:resources/gallery/Compass.svg")}
        rss_icon +: {svg:crate_resource("self:resources/gallery/Rss.svg")}
        new_posts_icon +: {svg:crate_resource("self:resources/gallery/ArrowUp.svg")}
        history_icon +: {svg:crate_resource("self:resources/gallery/History.svg")}
        settings_icon +: {svg:crate_resource("self:resources/gallery/Settings.svg")}
        folder_icon +: {svg:crate_resource("self:resources/gallery/FolderOpen.svg")}
        focus_pill +: {color:#xffc87c pixel:fn(){
            let sdf=Sdf2d.viewport(self.pos*self.rect_size)
            sdf.box(1.0,1.0,self.rect_size.x-2.0,self.rect_size.y-2.0,self.rect_size.y*0.25)
            sdf.stroke(self.color,2.0)
            return sdf.result
        }}
        focus_box +: {color:#xffc87c pixel:fn(){
            let sdf=Sdf2d.viewport(self.pos*self.rect_size)
            sdf.box(1.0,1.0,self.rect_size.x-2.0,self.rect_size.y-2.0,8.0)
            sdf.stroke(self.color,2.0)
            return sdf.result
        }}
        sheet +: {color:#x1a1a1a pixel:fn(){
            let sdf=Sdf2d.viewport(self.pos*self.rect_size)
            sdf.box(0.0,0.0,self.rect_size.x,self.rect_size.y,14.0)
            sdf.fill(self.color)
            return sdf.result
        }}
        segment +: {color:#x2e2e2e pixel:fn(){
            let sdf=Sdf2d.viewport(self.pos*self.rect_size)
            sdf.box(0.0,0.0,self.rect_size.x,self.rect_size.y,4.0)
            sdf.fill(self.color)
            return sdf.result
        }}
        account_card_surface +: {
            radii: instance(vec2(0.0))
            outline: instance(#0000)
            pixel:fn(){
            let sdf=Sdf2d.viewport(self.pos*self.rect_size)
            sdf.box_y(0.0,0.0,self.rect_size.x,self.rect_size.y,self.radii.x,self.radii.y)
            sdf.fill_keep(self.color)
            if self.outline.w > 0.0 { sdf.stroke(self.outline, 2.0) }
            return sdf.result
        }}
        first_segment +: {color:#x2e2e2e pixel:fn(){
            let sdf=Sdf2d.viewport(self.pos*self.rect_size)
            sdf.box_x(0.0,0.0,self.rect_size.x,self.rect_size.y,8.0,4.0)
            sdf.fill(self.color)
            return sdf.result
        }}
        last_segment +: {color:#x2e2e2e pixel:fn(){
            let sdf=Sdf2d.viewport(self.pos*self.rect_size)
            sdf.box_x(0.0,0.0,self.rect_size.x,self.rect_size.y,4.0,8.0)
            sdf.fill(self.color)
            return sdf.result
        }}
        refresh_icon +: {svg:crate_resource("self:resources/gallery/RefreshCw.svg")}
        copy_icon +: {svg:crate_resource("self:resources/gallery/Copy.svg")}
        user_round_icon +: {svg:crate_resource("self:resources/gallery/UserRound.svg")}
        ban_icon +: {svg:crate_resource("self:resources/gallery/Ban.svg")}
        pencil_icon +: {svg:crate_resource("self:resources/gallery/Pencil.svg")}
        back_icon +: {svg:crate_resource("self:resources/gallery/ChevronLeft.svg")}
        expand_icon +: {svg:crate_resource("self:resources/gallery/Maximize.svg")}
        shrink_icon +: {svg:crate_resource("self:resources/gallery/Minimize.svg")}
        close_icon +: {svg:crate_resource("self:resources/gallery/X.svg")}
        panel_icon +: {svg:crate_resource("self:resources/gallery/PanelLeft.svg")}
        search_icon +: {svg:crate_resource("self:resources/gallery/Search.svg")}
        sync_upload_icon +: {svg:crate_resource("self:resources/gallery/CloudUpload.svg")}
        update_download_icon +: {svg:crate_resource("self:resources/gallery/Download.svg")}
        keep_icon +: {svg:crate_resource("self:resources/gallery/CloudDownload.svg")}
        add_icon +: {svg:crate_resource("self:resources/gallery/ImagePlus.svg")}
        heading +: {color:#xffc87c text_style:theme.font_bold{font_family:display font_size:28.8}}
        welcome_heading_text +: {color:#xffffff text_style:theme.font_bold{font_family:welcome_display font_size:27.0}}
        brand +: {color:#xffc87c text_style:theme.font_bold{font_family:display font_size:19.2}}
        prompt_title +: {color:#xffffff text_style:theme.font_bold{font_family:semibold font_size:13.5}}
        confirm_button +: {pixel:fn(){
            let sdf=Sdf2d.viewport(self.pos*self.rect_size)
            sdf.box(0.5,0.5,self.rect_size.x-1.0,self.rect_size.y-1.0,7.0)
            sdf.fill_keep(self.color)
            sdf.stroke(mix(#x555555,self.color,step(0.5,self.color.x)),1.0)
            return sdf.result
        }}
        following_fold_fade +: {color:#x1a1a1a pixel:fn(){
            let alpha=clamp(self.pos.y,0.0,1.0)
            return vec4(self.color.xyz*alpha,alpha)
        }}
        suggestion_surface +: {color:#x242424 pixel:fn(){
            let sdf=Sdf2d.viewport(self.pos*self.rect_size)
            sdf.box(0.5,0.5,self.rect_size.x-1.0,self.rect_size.y-1.0,8.0)
            sdf.fill(self.color)
            return sdf.result
        }}
        nav_text +: {color:#xa6a6a6 text_style:theme.font_bold{font_family:semibold font_size:12.0}}
        counter +: {color:#xa6a6a6 text_style:theme.font_regular{font_family:regular font_size:10.5}}
        empty_text +: {color:#xa6a6a6 text_style:theme.font_regular{font_family:regular font_size:12.0}}
        empty_label +: {color:#xffffff text_style:theme.font_regular{font_family:medium font_size:9.0}}
        chip_text +: {color:#xffffff text_style:theme.font_bold{font_family:semibold font_size:9.75}}
        bar_text +: {color:#xffffff text_style:theme.font_regular{font_family:medium font_size:10.5}}
        menu_text +: {color:#xffffff text_style:theme.font_regular{font_family:medium font_size:11.25}}
        outline +: {accent: instance(#xffc87c) pixel:fn(){
            let sdf=Sdf2d.viewport(self.pos*self.rect_size)
            sdf.box_all(0.0,0.0,self.rect_size.x,self.rect_size.y,self.color.x,self.color.y,self.color.z,self.color.w)
            sdf.fill(self.accent)
            return sdf.result
        }}
        fillet +: {accent: instance(#xffc87c) pixel:fn(){
            let d=length((self.pos-self.color.xy)*self.rect_size)
            return self.accent * clamp(d-self.rect_size.x+0.5,0.0,1.0)
        }}
        menu_surface +: {color:#x1a1a1a pixel:fn(){
            let sdf=Sdf2d.viewport(self.pos*self.rect_size)
            sdf.box(0.0,0.0,self.rect_size.x,self.rect_size.y,10.0)
            sdf.fill(self.color)
            return sdf.result
        }}
        active_more +: {color:#x2e2e2e pixel:fn(){
            let sdf=Sdf2d.viewport(self.pos*self.rect_size)
            sdf.box(0.0,0.0,self.rect_size.x,self.rect_size.y,6.0)
            sdf.fill(self.color)
            return sdf.result
        }}
        surface +: {color:#x1a1a1a}
        capsule +: {color:#x2e2e2e pixel:fn(){
            let sdf=Sdf2d.viewport(self.pos*self.rect_size)
            sdf.box(0.0,0.0,self.rect_size.x,self.rect_size.y,self.rect_size.y*0.5)
            sdf.fill(self.color)
            return sdf.result
        }}
        placeholder +: {color:#x222222}
        title +: {color:#xffFFFF text_style: theme.font_bold{font_size:22}}
        info_title +: {color:#xffffff text_style:theme.font_bold{font_family:semibold font_size:13.2}}
        info_label +: {color:#xffffff text_style:theme.font_bold{font_family:semibold font_size:10.5}}
        explore_comment_italic +: {color:#xa6a6a6 text_style:theme.font_regular{font_family:italic font_size:10.5}}
        info_value +: {color:#xa6a6a6 text_style:theme.font_regular{font_family:regular font_size:10.5}}
        message +: {color:#xffffff text_style: theme.font_regular{font_size:14}}
    }
    startup() do #(App::script_component(vm)){
        ui: Root{
            main_window := Window{
                window.title: "GoonCave"
                window.inner_size: vec2(1024,768)
                pass.clear_color: #x000000
                body +: {
                    keyboard_resize:true
                    padding: Inset{top: mod.widgets.SAFE_INSET_PAD_TOP right: mod.widgets.SAFE_INSET_PAD_RIGHT bottom: mod.widgets.SAFE_INSET_PAD_BOTTOM left: mod.widgets.SAFE_INSET_PAD_LEFT}
                    flow: Overlay
                    event_order: EventOrder.Up
                    gallery := Gallery{}
                    report_text_bar := View{visible:false report_text := AccountInput{empty_text:"What you did, what you expected and what you saw." is_multiline:true}}
                    follow_add_bar := View{visible:false follow_add := AccountInput{empty_text:"tags · ~either · -not · score:>5"}}
                    follow_filter_bar := View{visible:false follow_filter := AccountInput{empty_text:"Name"}}
                    follow_text_bar := View{visible:false follow_text := AccountInput{empty_text:"One search per row" is_multiline:true}}
                    dav_url_bar := View{visible:false dav_url := AccountInput{empty_text:"https://cloud.example.org/remote.php/dav/files/you/GoonCave"}}
                    dav_user_bar := View{visible:false dav_user := AccountInput{}}
                    dav_pass_bar := View{visible:false dav_pass := AccountInput{is_password:true}}
                    account_address_bar := View{visible:false account_address := AccountInput{empty_text:"Any booru address"}}
                    account_user_bar := View{visible:false account_user := AccountInput{}}
                    account_api_bar := View{visible:false account_api := AccountInput{is_password:true}}
                    account_session_bar := View{visible:false account_session := AccountInput{is_password:true}}
                    account_a_bar := View{visible:false account_a := AccountInput{is_password:true}}
                    account_b_bar := View{visible:false account_b := AccountInput{is_password:true}}
                    account_engine_bar := View{visible:false account_engine := DropDown{width:Fill height:Fill margin:0 padding:Inset{left:12 right:26} draw_bg +: {border_radius:16.0 border_size:0.0}}}
                    manual_bar := View{
                        visible:false
                        manual_tag := TextInput{width:Fill height:Fill empty_text:"Add tag"
                            autocorrect:Disabled autocapitalize:None
                            padding: Inset{left:12 right:12}
                            draw_bg +: {pixel:fn(){return vec4(0.0)}}
                            draw_text +: {color:#xffffff color_empty:#xa6a6a6 color_empty_focus:#xa6a6a6 text_style.font_family:regular text_style.font_size:9}
                        }
                    }
                    category_bar := View{
                        visible:false
                        manual_category := DropDown{
                            width:Fill height:Fill margin:0 padding:Inset{left:12 right:26}
                            draw_bg +: {border_radius:16.0 border_size:0.0}
                            draw_text +: {color:#xffffff text_style.font_family:regular text_style.font_size:9}
                        }
                    }
                    edit_bar := View{
                        visible:false
                        edit_tags := TextInput{width:Fill height:Fill empty_text:"tags, separated by spaces"
                            keep_focus_on_submit:true
                            autocorrect:Disabled autocapitalize:None
                            padding: Inset{left:15 right:15}
                            draw_bg +: {pixel:fn(){return vec4(0.0)}}
                            draw_text +: {color:#xffffff color_empty:#xa6a6a6 color_empty_focus:#xa6a6a6 text_style.font_family:regular text_style.font_size:9}
                        }
                    }
                    trash_bar := View{
                        visible:false width:Fill height:Fit flow:Down padding:12 spacing:6
                        View{
                            width:Fill height:38 flow:Right spacing:6 align:Align{y:0.5}
                            trash_nav := Button{text:"‹ Library" height:Fill}
                            reload_trash := Button{text:"Reload" height:Fill}
                            restore_file := Button{visible:false text:"Restore" height:Fill}
                            empty_trash := Button{visible:false text:"Empty trash" height:Fill}
                        }
                        Label{text:"Trash · Select a file to restore it."}
                    }
                    toolbar := View{visible:false
                        tags := TextInput{width:Fill height:Fill empty_text:"tags · ~either · -not · stars:>5"
                            autocorrect:Disabled autocapitalize:None
                            padding: Inset{left:20 right:20}
                            draw_bg +: {pixel:fn(){return vec4(0.0)}}
                            draw_text +: {color:#xffffff color_empty:#xa6a6a6 color_empty_focus:#xa6a6a6 text_style.font_family:regular text_style.font_size:12}
                        }
                    }
                    bottom_bar := View{
                        width: Fill height: Fill align: Align{x:0.5 y:1.0}
                        padding: 12
                        flow: Down spacing: 6
                        refresh := Button{visible:false text:"Refresh library"}
                    }
                    playback := View{ visible:false width:Fill height:Fill player := VideoPlayer{visible:false} }
                }
            }
        }
    }
}

#[derive(Script, ScriptHook)]
pub struct App {
    #[live]
    ui: WidgetRef,
    #[rust]
    playing: Option<(bool, usize)>,
    #[rust]
    playback_rect: Option<Rect>,
    #[rust]
    playback_margin: f64,
    #[rust]
    following_fields: following::Fields,
    #[rust]
    account_fields: accounts::Fields,
    #[rust]
    sync_fields: [Option<Rect>; 3],
    #[rust]
    report_field: Option<Rect>,
    #[rust]
    input_rect: Option<Rect>,
    #[rust]
    focus_search_after_draw: bool,
    #[rust]
    manual_rect: Option<tags::Form>,
    #[rust]
    manual_generation: Option<usize>,
}

impl MediaLayout {
    fn draw_background(
        self,
        cx: &mut Cx2d,
        frame: Rect,
        colors: crate::appearance::Palette,
        page: &mut DrawColor,
        media: &mut DrawColor,
    ) {
        let fullscreen = self.back.is_none();
        page.color = Vec4f::from_u32(if fullscreen { 0x000000ff } else { colors.page });
        page.draw_abs(cx, frame);
        if !fullscreen {
            media.color = Vec4f::from_u32(colors.surface_media);
            // box_y takes half the 16px gallery corner radius.
            media.draw_vars.set_dyn_instance(cx, id!(radii), &[8., 8.]);
            media.draw_vars.set_dyn_instance(cx, id!(outline), &[0.; 4]);
            media.draw_abs(cx, self.media);
        }
    }
}

fn style_dropdown(cx: &mut Cx, mut field: DropDownRef, palette: crate::appearance::Palette) {
    let ink = Vec4f::from_u32(palette.foreground);
    let fill = Vec4f::from_u32(palette.muted);
    let hover = Vec4f::from_u32(palette.button_hover);
    script_apply_eval!(cx, field, {
        draw_text +: {
            color: #(ink) color_hover: #(ink) color_down: #(ink) color_focus: #(ink)
        }
        draw_bg +: {
            color: #(fill) color_hover: #(hover) color_down: #(hover) color_focus: #(fill)
            color_2: #(fill) color_2_hover: #(hover) color_2_down: #(hover) color_2_focus: #(fill)
            arrow_color: #(ink) arrow_color_hover: #(ink) arrow_color_down: #(ink) arrow_color_focus: #(ink)
        }
    });
}

fn style_field(cx: &mut Cx, mut field: TextInputRef, palette: crate::appearance::Palette) {
    let ink = Vec4f::from_u32(palette.foreground);
    let muted = Vec4f::from_u32(palette.muted_foreground);

    script_apply_eval!(cx, field, {
        draw_text +: {
            color: #(ink) color_hover: #(ink) color_down: #(ink) color_focus: #(ink)
            color_empty: #(muted) color_empty_hover: #(muted) color_empty_focus: #(muted)
        }
        draw_cursor +: {color: #(ink)}
    });
}

fn play(cx: &mut Cx, player: VideoPlayerRef, path: &std::path::Path) {
    #[cfg(target_os = "linux")]
    if path
        .extension()
        .and_then(|s| s.to_str())
        .is_some_and(|s| matches!(s.to_ascii_lowercase().as_str(), "mp4" | "mov" | "m4v"))
    {
        use makepad_mp4_session::{Mp4Session, Mp4SessionOptions};
        let session = Mp4Session::open(path, Mp4SessionOptions::default(), &cx.thread_spawner());
        let id = makepad_platform::register_media_playback_session(Box::new(session));
        player.play_playback_session(cx, id);
        return;
    }
    #[cfg(target_os = "android")]
    {
        let session = playback::Session::open(path.to_string_lossy().into_owned());
        let id = makepad_platform::register_media_playback_session(Box::new(session));
        player.play_playback_session(cx, id);
    }
    #[cfg(not(target_os = "android"))]
    player.open(cx, &path.to_string_lossy());
}

impl App {
    fn tag_input(&self, cx: &mut Cx, gallery: &Gallery) -> TextInputRef {
        if gallery.following.open {
            return self.ui.text_input(cx, ids!(follow_add));
        }
        if gallery.bulk.adding.is_some() {
            self.ui.text_input(cx, ids!(edit_tags))
        } else {
            self.ui.text_input(cx, ids!(tags))
        }
    }
    fn filters(&self, cx: &mut Cx, actions: &Actions, gallery: &mut Gallery) {
        let input = self.ui.text_input(cx, ids!(tags));
        if input.changed(actions).is_some() {
            gallery.edit(cx, &input, true);
        }
        let submit = input.returned(actions).is_some();
        let mut query = gallery.query.clone();
        if submit {
            gallery.completion.dismiss(cx, true);
            query.tags = input.text().trim().to_owned();
            gallery.chrome.close_overlay(true);
            gallery.area.redraw(cx);
        }
        let refresh = self.ui.button(cx, ids!(refresh)).clicked(actions);
        if gallery.query != query || refresh || (submit && gallery.error.is_some()) {
            gallery.search(cx, query);
        }
    }
}

fn dismiss_requested(event: &Event) -> bool {
    event.back_pressed() || matches!(event, Event::KeyDown(e) if e.key_code==KeyCode::Escape)
}

#[test]
fn inactive_layers_leave_android_back_for_the_viewer_or_system() {
    let event = Event::BackPressed {
        handled: Default::default(),
    };
    let mut chrome = chrome::Chrome::default();
    let mut trash = trash::Trash::default();
    assert!(!chrome.dismiss_requested(&event));
    assert!(!trash.dismiss_requested(&event));
    assert!(event.back_pressed());

    let event = Event::BackPressed {
        handled: Default::default(),
    };
    trash.open = true;
    assert!(trash.dismiss_requested(&event));
    assert!(!event.back_pressed());

    let event = Event::BackPressed {
        handled: Default::default(),
    };
    chrome.drawer = true;
    assert!(chrome.dismiss_requested(&event));
    assert!(!event.back_pressed());
}

#[cfg(any(target_os = "android", test))]
fn android_enter(event: &makepad_platform::event::TextInputEvent, previous: &str) -> bool {
    if event.was_paste || event.composition.is_some() {
        return false;
    }
    if let Some(state) = &event.full_state_sync {
        return state.composition.is_none() && state.text.strip_suffix('\n') == Some(previous);
    }
    event.input == "\n" && !event.replace_last
}

#[test]
fn single_line_enter_does_not_submit_pastes_or_composition() {
    let mut event = makepad_platform::event::TextInputEvent {
        input: "\n".into(),
        ..Default::default()
    };
    assert!(android_enter(&event, "fox"));
    event.was_paste = true;
    assert!(!android_enter(&event, "fox"));
    event.was_paste = false;
    event.composition = Some(0..1);
    assert!(!android_enter(&event, "fox"));
    event.composition = None;
    event.input = "fox\n".into();
    assert!(!android_enter(&event, ""));
}

fn preserve_video_pause(cx: &mut Cx, player: &VideoPlayerRef) {
    // Makepad handles the lifecycle on its Video, independently of VideoPlayer's controls.
    // Reconcile after Resume, before the platform consumes the resume and pause operations.
    if !player.is_playing() {
        player.video(cx).pause_playback(cx);
    }
}

#[test]
fn resuming_an_app_preserves_both_manual_pause_and_playback_intent() {
    use makepad_widgets::makepad_platform::event::VideoPlaybackPreparedEvent;
    let mut cx = Cx::new(Box::new(|_, _| {}));
    let widget = cx.with_vm(|vm| {
        makepad_widgets::script_mod(vm);
        let value = script_eval!(vm, { use mod.widgets.* VideoPlayer{} });
        WidgetRef::script_from_value(vm, value)
    });
    let player = widget.as_video_player();
    player.open(&mut cx, "/fixture.mp4");
    let video_id = cx
        .take_platform_ops()
        .into_iter()
        .find_map(|op| match op {
            CxOsOp::PrepareVideoPlayback(id, ..) => Some(id),
            _ => None,
        })
        .expect("the fixture video must be preparing");
    widget.handle_event(
        &mut cx,
        &Event::VideoPlaybackPrepared(VideoPlaybackPreparedEvent {
            video_id,
            video_width: 16,
            video_height: 9,
            duration: 1000,
            is_seekable: true,
            video_tracks: Vec::new(),
            audio_tracks: Vec::new(),
        }),
        &mut Scope::empty(),
    );

    widget.handle_event(&mut cx, &Event::Pause, &mut Scope::empty());
    assert!(player.is_playing(), "backgrounding kept the intent to play");
    widget.handle_event(&mut cx, &Event::Resume, &mut Scope::empty());
    preserve_video_pause(&mut cx, &player);
    assert!(player.video(&mut cx).is_playing());

    player.pause(&mut cx);
    widget.handle_event(&mut cx, &Event::Pause, &mut Scope::empty());
    widget.handle_event(&mut cx, &Event::Resume, &mut Scope::empty());
    preserve_video_pause(&mut cx, &player);
    assert!(!player.is_playing());
    assert!(player.video(&mut cx).is_paused());
}

impl AppMain for App {
    fn single_instance() -> bool {
        cfg!(target_os = "linux") && std::path::Path::new("/.flatpak-info").is_file()
    }

    fn script_mod(vm: &mut ScriptVm) -> ScriptValue {
        makepad_widgets::script_mod(vm);
        self::script_mod(vm)
    }

    fn handle_event(&mut self, cx: &mut Cx, event: &Event) {
        let widget = self.ui.widget(cx, ids!(gallery));
        if let Some(mut gallery) = widget.borrow_mut::<Gallery>() {
            if gallery.update_dialog_input(cx, event) {
                return;
            }
        }

        if matches!(
            event,
            Event::MouseDown(_)
                | Event::TouchUpdate(_)
                | Event::KeyDown(_)
                | Event::Scroll(_)
                | Event::TextInput(_)
                | Event::Resume
        ) {
            gooncave_core::note_activity();
        }
        #[cfg(target_os = "android")]
        let enter = Event::ImeAction(makepad_platform::event::ImeActionEvent {
            action: makepad_platform::event::ImeAction::Done,
        });
        #[cfg(target_os = "android")]
        let event = if let Event::TextInput(text) = event {
            let field = [
                self.ui.widget(cx, ids!(follow_add)),
                self.ui.widget(cx, ids!(follow_filter)),
                self.ui.widget(cx, ids!(manual_tag)),
                self.ui.widget(cx, ids!(edit_tags)),
                self.ui.widget(cx, ids!(tags)),
            ]
            .into_iter()
            .find(|field| field.key_focus(cx));
            if field.is_some_and(|field| android_enter(text, &field.text())) {
                &enter
            } else {
                event
            }
        } else {
            event
        };
        if matches!(
            event,
            Event::MouseDown(_)
                | Event::MouseUp(_)
                | Event::MouseMove(_)
                | Event::TouchUpdate(_)
                | Event::Scroll(_)
                | Event::KeyDown(_)
                | Event::BackPressed { .. }
                | Event::FingerCancel(_)
        ) {
            let widget = self.ui.widget(cx, ids!(gallery));
            if let Some(mut g) = widget.borrow_mut::<Gallery>() {
                if g.settings.shortcuts.open && dismiss_requested(event) {
                    g.dismiss_shortcuts(cx);
                    return;
                }
                if g.detail.as_ref().is_some_and(|d| d.sources.is_some()) {
                    g.source_input(cx, event);
                    return;
                }
            };
        }
        let mut handled = false;
        if let Event::KeyDown(e) = event {
            let widget = self.ui.widget(cx, ids!(gallery));
            if let Some(mut gallery) = widget.borrow_mut::<Gallery>() {
                if gallery.welcome_open() {
                    gallery.welcome_input(cx, event);
                    return;
                }
                let input = self.tag_input(cx, &gallery);
                if gallery.accounts.open {
                    handled = self.account_key(cx, e, &mut gallery);
                } else if gallery.settings.open && gallery.settings.file_sources.open {
                    handled = gallery.file_sources_editing()
                        && self.file_sources_field_key(cx, e, &mut gallery);
                } else if gallery.settings.open && gallery.settings.backup.open {
                    handled = self.sync_field_key(cx, e);
                } else {
                    let opens_recents = e.key_code == KeyCode::ArrowDown
                        && !gallery.completion.visible()
                        && self.ui.widget(cx, ids!(tags)).key_focus(cx)
                        && gallery.open_recent_searches(cx, &input);
                    if opens_recents || gallery.completion.key(e.key_code) {
                        gallery.finish_pick(cx, &input);
                        gallery.area.redraw(cx);
                        return;
                    }
                }
                if !gallery.accounts.open && gallery.explore.editing {
                    use explore::panel::PanelKey;
                    let field = self.ui.widget(cx, ids!(tags)).key_focus(cx);
                    if let Some(action) =
                        gallery
                            .explore
                            .panel
                            .key(e.key_code, e.modifiers.shift, field)
                    {
                        match action {
                            PanelKey::FocusField => input.set_key_focus(cx),
                            PanelKey::FocusControl => cx.set_key_focus(gallery.area),
                            PanelKey::Activate(action) => gallery.explore_panel_action(cx, action),
                        }
                        gallery.area.redraw(cx);
                        handled = true;
                    }
                } else if !gallery.accounts.open
                    && !gallery.following.open
                    && !gallery.explore.open
                    && !gallery.settings.open
                {
                    handled = gallery.chrome_key(cx, e, &input);
                }
            };
        }
        // Android can replay a focused field's IME request during Back dismissal.
        #[cfg(target_os = "android")]
        if matches!(
            event,
            Event::VirtualKeyboard(
                VirtualKeyboardEvent::WillHide { .. } | VirtualKeyboardEvent::DidHide { .. }
            )
        ) && (self.ui.widget(cx, ids!(tags)).key_focus(cx)
            || self.ui.widget(cx, ids!(manual_tag)).key_focus(cx)
            || self.ui.widget(cx, ids!(edit_tags)).key_focus(cx))
        {
            self.ui.widget(cx, ids!(gallery)).set_key_focus(cx);
        }
        if !handled && !self.video_overlay_event(cx, event) {
            self.ui.handle_event(cx, event, &mut Scope::empty());
        }
        if matches!(event, Event::Resume) && self.playing.is_some() {
            preserve_video_pause(cx, &self.ui.video_player(cx, ids!(player)));
        }
        let gallery = self.ui.widget(cx, ids!(gallery));
        let Some(mut gallery) = gallery.borrow_mut::<Gallery>() else {
            return;
        };
        if gallery.welcome_open() {
            return;
        }
        self.notice_events(cx, event, &mut gallery);
        if self.following_events(cx, event, &mut gallery) {
            return;
        }
        if self.account_events(cx, event, &mut gallery) {
            return;
        }
        if gallery.chrome.filters && self.ui.widget(cx, ids!(tags)).key_focus(cx) && !handled {
            gallery.chrome.input_focused();
        }
        if std::mem::take(&mut gallery.chrome.sync_tags) {
            self.ui
                .text_input(cx, ids!(tags))
                .set_text(cx, &gallery.query.tags);
        }
        if gallery.chrome.reset {
            gallery.chrome.reset = false;
            let input = self.ui.text_input(cx, ids!(tags));
            gallery.completion.dismiss(cx, true);
            input.set_text(cx, "");
            if gallery.chrome.filters {
                input.take_key_focus_from_user(cx);
                gallery.chrome.input_focused();
            }
            if !gallery.chrome.filters || !gallery.query.tags.is_empty() {
                let mut query = gallery.query.clone();
                query.tags.clear();
                gallery.search(cx, query);
            }
            gallery.area.redraw(cx);
        }
        if gallery.main_page()
            && !gallery.trash.busy()
            && !gallery.settings.open
            && gallery.chrome.dismiss_requested(event)
        {
            gallery
                .chrome
                .close_overlay(matches!(event, Event::KeyDown(_)));
            gallery.completion.dismiss(cx, true);
            gallery.area.redraw(cx);
        }
        if gallery.settings.file_sources.open {
            self.file_sources_field(cx, event, &mut gallery);
        } else {
            self.device_sync_fields(cx, event, &mut gallery);
        }
        self.report_field(cx, event, &mut gallery);
        if std::mem::take(&mut gallery.chrome.update) {
            gallery.open_update_notes(cx);
        }
        if self.settings_events(cx, event, &mut gallery) {
            if self.manual_rect.is_some() || self.playing.is_some() {
                self.manual_events(cx, event, &mut gallery);
                self.sync_playback(cx, &gallery);
            }
            return;
        }
        if self.trash_events(cx, event, &mut gallery) {
            self.manual_events(cx, event, &mut gallery);
            return;
        }
        if !gallery.trash.open {
            self.imports(cx, event, &mut gallery);
        }
        let was_editing = self.bulk_events(cx, event, &mut gallery);
        self.selection_bar(cx, event, &mut gallery, was_editing);
        gallery.removal_event(cx, event);
        if !gallery.explore.open && gallery.detail.is_some() && event.back_pressed() {
            gallery.leave_detail(cx);
            gallery.area.redraw(cx);
        }
        if gallery.explore.editing && !gallery.explore.subscriptions() {
            let input = self.ui.text_input(cx, ids!(tags));
            gallery.search_event(cx, event, &input);
            if self
                .input_rect
                .is_some_and(|rect| search::search_field_clicked(event, rect))
            {
                gallery.open_recent_searches(cx, &input);
            } else if !self.ui.widget(cx, ids!(tags)).key_focus(cx) {
                gallery.dismiss_recent_searches(cx);
            } else if let Event::MouseMove(event) = event {
                if gallery.completion.hover(event.abs) {
                    gallery.area.redraw(cx);
                }
            }
        } else if !gallery.explore.open && !gallery.trash.open && gallery.detail.is_none() {
            let input = self.tag_input(cx, &gallery);
            gallery.search_event(cx, event, &input);
        }
        if let Event::Actions(actions) = event {
            if gallery.explore.open {
                let input = self.ui.text_input(cx, ids!(tags));
                if gallery.explore.editing {
                    if input.changed(actions).is_some() || input.returned(actions).is_some() {
                        gallery.explore.draft = input.text();
                        if input.returned(actions).is_some() {
                            gallery.confirm_search(cx);
                        } else {
                            gallery.edit(cx, &input, true);
                            if let Some(old) = gallery.explore.debounce.take() {
                                cx.stop_timer(old);
                            }
                            gallery.explore.debounce = Some(cx.start_timeout(search::SEARCH_DELAY));
                            gallery.area.redraw(cx);
                        }
                    }
                }
            } else if !gallery.trash.open
                && gallery.detail.is_none()
                && !was_editing
                && gallery.bulk.adding.is_none()
            {
                self.filters(cx, actions, &mut gallery);
            }
        }
        self.ui.button(cx, ids!(refresh)).set_visible(
            cx,
            !gallery.trash.open
                && !gallery.explore.open
                && gallery.refresh
                && gallery.selection.ids.is_empty()
                && gallery.detail.is_none()
                && gallery.bulk.adding.is_none(),
        );
        let frame = gallery.area.rect(cx);
        if gallery.chrome.animate(cx, event, frame) {
            gallery.area.redraw(cx);
        }
        if gallery
            .explore
            .debounce
            .is_some_and(|t| t.is_event(event).is_some())
        {
            gallery.explore.debounce = None;
            gallery.explore_submit(cx, false);
        }
        if std::mem::take(&mut gallery.explore.sync) {
            self.ui
                .text_input(cx, ids!(tags))
                .set_text(cx, &gallery.explore.draft);
        }
        let input_rect = if gallery.explore.editing && !gallery.explore.subscriptions() {
            gallery.chrome.has_text = !gallery.explore.draft.is_empty();
            gallery.explore.panel.editor(gallery.chrome.has_text)
        } else if gallery.main_page() && gallery.chrome.showing_search() {
            if matches!(
                event,
                Event::Actions(_)
                    | Event::Draw(_)
                    | Event::KeyDown(_)
                    | Event::MouseUp(_)
                    | Event::TouchUpdate(_)
            ) {
                let has_text = !self.ui.text_input(cx, ids!(tags)).text().is_empty();
                if gallery.chrome.has_text != has_text {
                    gallery.chrome.has_text = has_text;
                    gallery.area.redraw(cx);
                }
            }
            Some(gallery.chrome.panel(frame).editor(gallery.chrome.has_text))
        } else {
            None
        };
        // The text field has no focusable draw area until its first visible frame.
        if self.focus_search_after_draw && matches!(event, Event::Draw(_)) {
            self.focus_search_after_draw = false;
            if input_rect.is_some() && self.input_rect.is_some() {
                self.ui.text_input(cx, ids!(tags)).set_key_focus(cx);
            }
        }
        if self.input_rect != input_rect {
            let toolbar = self.ui.view(cx, ids!(toolbar));
            toolbar.set_visible(cx, input_rect.is_some());
            if let Some(r) = input_rect {
                if self.input_rect.is_none() {
                    style_field(cx, self.ui.text_input(cx, ids!(tags)), gallery.palette());
                    let hint = if gallery.explore.editing && gallery.explore.history() {
                        "tags"
                    } else if gallery.explore.editing {
                        "tags · ~either · -not · score:>5"
                    } else {
                        "tags · ~either · -not · stars:>5"
                    };
                    self.ui
                        .text_input(cx, ids!(tags))
                        .set_empty_text(cx, hint.into());
                }
                toolbar.set_walk(
                    cx,
                    Walk {
                        abs_pos: Some(r.pos),
                        width: Size::Fixed(r.size.x),
                        height: Size::Fixed(r.size.y),
                        ..Default::default()
                    },
                );
                if self.input_rect.is_none() {
                    self.focus_search_after_draw = gallery.chrome.open_input();
                }
            } else {
                self.focus_search_after_draw = false;
                cx.set_key_focus(gallery.area);
            }
            self.input_rect = input_rect;
        }
        self.manual_events(cx, event, &mut gallery);
        self.sync_playback(cx, &gallery);
    }
}

impl App {
    fn sync_playback(&mut self, cx: &mut Cx, gallery: &Gallery) {
        let frame = gallery.area.rect(cx);
        let video = if gallery.settings.open {
            None
        } else if gallery.explore.open {
            gallery
                .explore
                .detail
                .as_ref()
                .and_then(|d| d.video().map(|p| ((true, d.token()), p)))
        } else {
            gallery
                .detail
                .as_ref()
                .and_then(|d| d.video.as_deref().map(|p| ((false, d.generation), p)))
        };
        let generation = video.map(|(id, _)| id);
        let layout = video.and_then(|_| gallery.video_layout(frame));
        let bounds = layout.map(|layout| layout.media);
        let margin = layout.map_or(0., |layout| {
            video_overlay::transport_margin(layout, gallery.settings.fullscreen_actions)
        });
        if self.playback_margin != margin || self.playback_rect != bounds {
            let bar = self.ui.widget(cx, ids!(player.controls.bottom_row.bar));
            if let Some(mut bar) = bar.borrow_mut::<GaussRoundedView>() {
                bar.walk.margin.right = margin;
                bar.redraw(cx);
            }
            if let Some(rect) = bounds {
                let (skip, elapsed) = video_overlay::transport_labels(rect.size.x, margin);
                bar.widget(cx, ids!(skip_button)).set_visible(cx, skip);
                bar.widget(cx, ids!(elapsed)).set_visible(cx, elapsed);
            }
            self.playback_margin = margin;
        }
        if self.playback_rect != bounds {
            let playback = self.ui.view(cx, ids!(playback));
            playback.set_visible(cx, bounds.is_some());
            if let Some(rect) = bounds {
                playback.set_walk(
                    cx,
                    Walk {
                        abs_pos: Some(rect.pos),
                        width: Size::Fixed(rect.size.x),
                        height: Size::Fixed(rect.size.y),
                        ..Default::default()
                    },
                );
            }
            self.playback_rect = bounds;
        }
        if self.playing != generation {
            let player = self.ui.video_player(cx, ids!(player));
            if self.playing.is_some() {
                player.stop(cx);
            }
            self.ui
                .widget(cx, ids!(player))
                .set_visible(cx, video.is_some());
            if let Some((_, path)) = video {
                let mut controls = self.ui.widget(cx, ids!(player.controls));
                let seconds = f64::from(gallery.settings.video_skip);
                script_apply_eval!(cx, controls, {skip_secs: #(seconds)});
                // Makepad's two anonymous hint labels are independent of skip_secs.
                let label = seconds.to_string();
                for hint in [ids!(hint_back), ids!(hint_forward)] {
                    controls.widget(cx, hint).children(&mut |_, child| {
                        if child.borrow::<Label>().is_some() {
                            child.set_text(cx, &label);
                        }
                    });
                }
                play(cx, player, path);
            }
            self.playing = generation;
            cx.redraw_all();
        }
    }
}

fn cover_scale(image: (usize, usize), bounds: Vec2d) -> Vec2f {
    let ratio = (bounds.x * image.1 as f64) / (bounds.y * image.0 as f64);
    vec2(ratio.min(1.) as f32, ratio.recip().min(1.) as f32)
}

fn draw_thumbnail(
    cx: &mut Cx2d,
    picture: &mut makepad_widgets::image::DrawImage,
    texture: &Texture,
    bounds: Rect,
) {
    let scale = texture
        .get_format(cx)
        .vec_width_height()
        .map_or(vec2(1., 1.), |size| cover_scale(size, bounds.size));
    picture.draw_vars.set_texture(0, texture);
    picture.image_scale = scale;
    picture.image_pan = (vec2(1., 1.) - scale) * 0.5;
    picture.draw_abs(cx, bounds);
    picture.image_scale = vec2(1., 1.);
    picture.image_pan = vec2(0., 0.);
}

#[test]
fn thumbnails_crop_instead_of_squeezing_strips_or_wide_images() {
    assert_eq!(cover_scale((100, 400), dvec2(150., 300.)), vec2(1., 0.5));
    assert_eq!(cover_scale((400, 100), dvec2(90., 90.)), vec2(0.25, 1.));
    assert_eq!(cover_scale((300, 200), dvec2(150., 100.)), vec2(1., 1.));
}

const GAP: f64 = 8.;
const PADDING: f64 = 16.;
const HEADER_HEIGHT: f64 = 104.;

#[derive(Default)]
struct Detail {
    file_id: String,
    kept: Option<bool>,
    generation: usize,
    index: usize,
    image: Option<(Texture, Vec2d)>,
    video: Option<std::path::PathBuf>,
    failed: bool,
    original_error: Option<String>,
    retry_original: Option<Rect>,
    zoom: Zoom,
    fullscreen: bool,
    pull: FullscreenPull,
    info: info::Rows,
    tags: Option<Result<tags::Panel, String>>,
    tags_height: f64,
    editor: tags::Editor,
    tag_menu: Option<tag_menu::Menu>,
    sources: Option<sources::Dialog>,
    scroll: f64,
    buffered: Option<animation::Frame>,
    timer: Option<Timer>,
    paused: bool,
}

impl Detail {
    fn layout_unscrolled(&self, frame: Rect, file: &File) -> MediaLayout {
        let size = self
            .image
            .as_ref()
            .map(|(_, size)| *size)
            .unwrap_or_else(|| {
                dvec2(
                    file.width.unwrap_or_default() as f64,
                    file.height.unwrap_or_default() as f64,
                )
            });
        MediaLayout::new(frame, size, self.fullscreen)
    }
    fn layout(&self, frame: Rect, file: &File) -> MediaLayout {
        let mut layout = self.layout_unscrolled(frame, file);
        if !self.fullscreen {
            let offset = self.offset(frame, layout.media);
            layout.media.pos.y -= offset;
            layout.toggle.pos.y -= offset;
            if let Some(back) = &mut layout.back {
                back.pos.y -= offset;
            }
        }
        layout
    }
    fn retry_failed_original(&mut self) {
        self.failed = false;
        self.original_error = None;
        self.retry_original = None;
    }

    fn toggle_fullscreen(&mut self) {
        self.fullscreen = !self.fullscreen;
        self.zoom = Zoom::default();
    }

    fn finish_pull(
        &mut self,
        frame: Rect,
        media: Rect,
        seconds: f64,
        cancelled: bool,
    ) -> Option<bool> {
        let picture = self
            .image
            .as_ref()
            .map(|(_, size)| self.zoom.fit(media, *size));
        self.pull
            .finish(self.fullscreen, seconds, frame.size.y, picture, cancelled)
    }

    fn present(&mut self, cx: &mut Cx, worker: &Worker) {
        if self.paused || self.timer.is_some() {
            return;
        }
        let Some(frame) = self.buffered.take() else {
            return;
        };
        let size = dvec2(frame.pixels.width as f64, frame.pixels.height as f64);
        self.image = Some((frame.pixels.into_new_texture(cx), size));
        self.timer = Some(cx.start_timeout(frame.delay.as_secs_f64()));
        if worker.send.send(Request::Advance(self.generation)).is_err() {
            self.failed = true;
        }
    }
}

#[derive(Script, ScriptHook, Widget)]
pub struct Gallery {
    #[uid]
    uid: WidgetUid,
    #[walk]
    walk: Walk,
    #[redraw]
    #[rust]
    area: Area,
    #[rust]
    video_overlay: video_overlay::Overlay,
    #[live]
    picture: makepad_widgets::image::DrawImage,
    #[live]
    account_globe_icon: DrawSvg,
    #[live]
    account_plus_icon: DrawSvg,
    #[live]
    account_warning_icon: DrawSvg,
    #[live]
    account_minus_icon: DrawSvg,
    #[live]
    account_next_icon: DrawSvg,
    #[live]
    settings_palette_icon: DrawSvg,
    #[live]
    welcome_sun_icon: DrawSvg,
    #[live]
    welcome_moon_icon: DrawSvg,
    #[live]
    welcome_monitor_icon: DrawSvg,
    #[live]
    settings_keyboard_icon: DrawSvg,
    #[live]
    settings_users_icon: DrawSvg,
    #[live]
    settings_source_icon: DrawSvg,
    #[live]
    settings_blacklist_icon: DrawSvg,
    #[live]
    settings_backup_icon: DrawSvg,
    #[live]
    settings_extra_icon: DrawSvg,
    #[live]
    settings_report_icon: DrawSvg,
    #[live]
    report_logs_icon: DrawSvg,
    #[live]
    extra_move_icon: DrawSvg,
    #[live]
    extra_pointer_icon: DrawSvg,
    #[live]
    extra_fast_icon: DrawSvg,
    #[live]
    extra_delete_photo_icon: DrawSvg,
    #[live]
    extra_vote_icon: DrawSvg,
    #[live]
    extra_layers_icon: DrawSvg,
    #[live]
    extra_columns_icon: DrawSvg,
    #[live]
    extra_stats_icon: DrawSvg,
    #[live]
    extra_drive_icon: DrawSvg,
    #[live]
    extra_upscale_icon: DrawSvg,
    #[live]
    explore_filled_heart_icon: DrawSvg,
    #[live]
    explore_menu_surface: DrawColor,
    #[live]
    quick_none: DrawColor,
    #[live]
    explore_menu_corner: DrawColor,
    #[live]
    explore_menu_row: DrawColor,
    #[live]
    explore_menu_focus: DrawColor,
    #[live]
    account_heart_icon: DrawSvg,
    #[live]
    account_key_icon: DrawSvg,
    #[live]
    success_icon: DrawSvg,
    #[live]
    failure_icon: DrawSvg,
    #[live]
    pending_icon: DrawSvg,
    #[live]
    eye_icon: DrawSvg,
    #[live]
    hidden_icon: DrawSvg,
    #[live]
    clock_icon: DrawSvg,
    #[live]
    star_icon: DrawSvg,
    #[live]
    tag_icon: DrawSvg,
    #[live]
    tags_icon: DrawSvg,
    #[live]
    all_icon: DrawSvg,
    #[live]
    explore_vote_up_icon: DrawSvg,
    #[live]
    explore_vote_up_filled_icon: DrawSvg,
    #[live]
    explore_vote_down_icon: DrawSvg,
    #[live]
    explore_vote_down_filled_icon: DrawSvg,
    #[live]
    explore_share_icon: DrawSvg,
    #[live]
    more_icon: DrawSvg,
    #[live]
    delete_icon: DrawSvg,
    #[live]
    check_icon: DrawSvg,
    #[live]
    images_icon: DrawSvg,
    #[live]
    image_icon: DrawSvg,
    #[live]
    pool_play_icon: DrawSvg,
    #[live]
    video_icon: DrawSvg,
    #[live]
    explore_icon: DrawSvg,
    #[live]
    rss_icon: DrawSvg,
    #[live]
    new_posts_icon: DrawSvg,
    #[live]
    history_icon: DrawSvg,
    #[live]
    settings_icon: DrawSvg,
    #[live]
    folder_icon: DrawSvg,
    #[live]
    focus_pill: DrawColor,
    #[live]
    focus_box: DrawColor,
    #[live]
    sheet: DrawColor,
    #[live]
    segment: DrawColor,
    #[live]
    account_card_surface: DrawColor,
    #[live]
    first_segment: DrawColor,
    #[live]
    last_segment: DrawColor,
    #[live]
    refresh_icon: DrawSvg,
    #[live]
    copy_icon: DrawSvg,
    #[live]
    user_round_icon: DrawSvg,
    #[live]
    ban_icon: DrawSvg,
    #[live]
    pencil_icon: DrawSvg,
    #[live]
    back_icon: DrawSvg,
    #[live]
    expand_icon: DrawSvg,
    #[live]
    shrink_icon: DrawSvg,
    #[live]
    close_icon: DrawSvg,
    #[live]
    panel_icon: DrawSvg,
    #[live]
    search_icon: DrawSvg,
    #[live]
    sync_upload_icon: DrawSvg,
    #[live]
    keep_icon: DrawSvg,
    #[live]
    update_download_icon: DrawSvg,
    #[live]
    add_icon: DrawSvg,
    #[live]
    heading: DrawText,
    #[live]
    welcome_heading_text: DrawText,
    #[live]
    brand: DrawText,
    #[live]
    prompt_title: DrawText,
    #[live]
    following_fold_fade: DrawColor,
    #[live]
    suggestion_surface: DrawColor,
    #[live]
    confirm_button: DrawColor,
    #[live]
    nav_text: DrawText,
    #[live]
    empty_text: DrawText,
    #[live]
    empty_label: DrawText,
    #[live]
    chip_text: DrawText,
    #[live]
    counter: DrawText,
    #[live]
    capsule: DrawColor,
    #[live]
    bar_text: DrawText,
    #[live]
    menu_text: DrawText,
    #[live]
    outline: DrawColor,
    #[live]
    fillet: DrawColor,
    #[live]
    menu_surface: DrawColor,
    #[live]
    active_more: DrawColor,
    #[live]
    surface: DrawColor,
    #[rust]
    chrome: chrome::Chrome,
    #[live]
    placeholder: DrawColor,
    #[live]
    info_title: DrawText,
    #[live]
    info_label: DrawText,
    #[live]
    explore_comment_italic: DrawText,
    #[live]
    info_value: DrawText,
    #[live]
    message: DrawText,
    #[live]
    title: DrawText,
    #[rust]
    detail: Option<Detail>,
    #[rust]
    selection: selection::Selection,
    #[rust]
    bulk: bulk::Bulk,
    #[rust]
    subscriptions: HashSet<String>,
    #[rust]
    saved_searches: HashSet<String>,
    #[rust]
    pending_sources: sources::Pending,
    #[rust]
    saving_source: Option<String>,
    #[rust]
    viewer_actions: viewer_actions::State,
    #[rust]
    explore: explore::State,
    #[rust]
    post_votes: explore::vote::State,
    #[rust]
    post_favorites: explore::favorite::State,
    #[rust]
    following: following::State,
    #[rust]
    accounts: accounts::State,
    #[rust]
    favorites: accounts::favorites::State,
    #[rust]
    site_refresh: accounts::refresh::State,
    #[rust]
    account_logos: HashMap<usize, Option<accounts::list::AccountLogoDraw>>,
    #[rust]
    explore_logos: Option<Option<Texture>>,
    #[rust]
    blacklist: HashSet<String>,
    #[rust]
    dialog: Option<chrome::prompt::Confirmation>,
    #[rust]
    trash: trash::Trash,
    #[rust]
    settings: settings::Panel,
    #[rust]
    welcome: welcome::State,
    #[rust]
    points: Vec<(DigitId, Vec2d)>,
    #[rust]
    pinching: bool,
    #[rust]
    moved: bool,
    #[rust]
    generation: usize,
    #[rust]
    original_loading: Option<usize>,
    #[rust]
    viewport: Rect,
    #[rust]
    worker: Option<Worker>,
    #[rust]
    grid: Option<Grid>,
    #[rust]
    grid_width: f64,
    #[rust]
    scroll: f64,
    #[rust]
    grid_scroll: f64,
    #[rust]
    files: Vec<File>,
    #[rust]
    query: Query,
    #[rust]
    completion: search::Completion,
    #[rust]
    ready: bool,
    #[rust]
    scanning: bool,
    #[rust]
    importing: std::collections::VecDeque<imports::Notice>,
    #[rust]
    notice_timer: Option<Timer>,
    #[rust]
    notices: std::collections::VecDeque<imports::Notice>,
    #[rust]
    refresh: bool,
    #[rust]
    updated: bool,
    #[rust]
    page_mode: PageMode,
    #[rust]
    revision: usize,
    #[rust]
    max_columns: usize,
    #[rust]
    explore_stack_duplicates: bool,
    #[rust]
    stars_enabled: bool,
    #[rust]
    total: Option<usize>,
    #[rust]
    loading: bool,
    #[rust]
    error: Option<String>,
    #[rust]
    pending: HashSet<usize>,
    #[rust]
    images: HashMap<String, Option<Texture>>,
}

impl Gallery {
    fn search(&mut self, cx: &mut Cx, query: Query) {
        self.reload(cx, query, PageMode::Append);
    }

    fn reload(&mut self, cx: &mut Cx, query: Query, mode: PageMode) {
        if self.query.order != query.order {
            self.request(cx, Request::SaveOrder(query.order));
        }
        self.refresh = false;
        self.updated = false;
        self.revision = self.revision.wrapping_add(1);
        self.selection.cancel(cx);
        self.selection.consumed = true;
        self.error = None;
        self.pending.clear();
        self.area.redraw(cx);
        self.loading = mode == PageMode::Imported;
        if self.loading {
            self.request(cx, Request::Page(self.revision, query.clone(), 0));
        } else {
            if self.query != query && !self.trash.open {
                self.images.retain(|_, texture| texture.is_some());
            } else {
                self.images.clear();
            }
            self.files.clear();
            self.grid = None;
            self.total = None;
            self.scroll = 0.;
        }
        self.page_mode = mode;
        self.query = query;
    }

    fn leave_detail(&mut self, cx: &mut Cx) {
        if let Some(detail) = self.detail.as_mut().filter(|d| d.fullscreen) {
            detail.toggle_fullscreen();
        } else {
            self.close(cx);
        }
    }
    fn close(&mut self, cx: &mut Cx) {
        self.close_viewer(cx, true);
    }

    fn close_viewer(&mut self, cx: &mut Cx, return_to_history: bool) {
        self.commit_viewer_star(cx);
        if let Some(detail) = self.detail.take() {
            if let Some(timer) = detail.timer {
                cx.stop_timer(timer);
            }
            self.request(cx, Request::ReleaseOriginal(detail.file_id));
        }
        self.restore_local_history(cx, return_to_history);
    }
    fn open(&mut self, cx: &mut Cx, index: usize) {
        self.completion.dismiss(cx, true);
        if self.page_mode != PageMode::Imported
            && index < self.files.len()
            && !self.viewer_file_hidden(index)
        {
            self.close(cx);
            self.generation = self.generation.wrapping_add(1);
            self.detail = Some(Detail {
                file_id: self.files[index].id.clone(),
                generation: self.generation,
                info: if self.welcome.appearance.shows(Section::Info) {
                    info::rows(&self.files[index], self.stars_enabled)
                } else {
                    Vec::new()
                },
                index,
                ..Default::default()
            });
            self.request(
                cx,
                Request::LibraryOpened(
                    self.files[index].id.clone(),
                    (!self.viewer_actions.keep_all).then_some(self.generation),
                ),
            );
            if self.welcome.appearance.shows(Section::Tags) {
                self.request(
                    cx,
                    Request::Tags(self.generation, self.files[index].id.clone()),
                );
            }
        }
    }

    fn step(&mut self, cx: &mut Cx, direction: isize) {
        if let Some(detail) = &self.detail {
            if let Some(index) = self.viewer_step_index(detail.index, direction) {
                if direction != 0 {
                    let fullscreen = detail.fullscreen;
                    self.open(cx, index);
                    if let Some(detail) = &mut self.detail {
                        detail.fullscreen = fullscreen;
                    }
                }
            }
        }
    }

    fn input(&mut self, cx: &mut Cx, event: &Event) {
        let frame = self.area.rect(cx);
        let layout = self
            .detail
            .as_ref()
            .map(|d| d.layout(frame, &self.files[d.index]));
        let media = layout.map_or(frame, |l| l.media);
        let center = media.pos + media.size * 0.5;
        let hit = event.hits(cx, self.area);
        if self.suggestion_gesture(cx, &hit) {
            return;
        }
        match hit {
            Hit::FingerDown(e) => {
                if !e.device.is_primary_hit() {
                    return;
                }
                self.chrome.pointer(e.device.is_touch());
                if self.chrome.filters
                    && self.chrome.has_text
                    && self.chrome.panel(frame).clear().contains(e.abs)
                {
                    cx.fingers.mark_press_as_keeping_key_focus(e.digit_id);
                } else {
                    cx.set_key_focus(self.area);
                }
                if self.points.is_empty() {
                    if e.device.is_touch() && self.main_page() && self.selection.ids.is_empty() {
                        self.chrome.start_drag(frame, e.abs, e.time);
                    }
                    self.pinching = false;
                    self.moved = false;
                    let eligible = self.settings.pull_fullscreen
                        && e.device.is_touch()
                        && layout.is_some_and(|layout| {
                            media.contains(e.abs)
                                && !layout.toggle.contains(e.abs)
                                && !layout.back.is_some_and(|back| back.contains(e.abs))
                        })
                        && !self.viewer_action_hit(frame, e.abs);
                    if let Some(detail) = &mut self.detail {
                        detail.pull.begin(
                            eligible
                                && detail.image.is_some()
                                && detail.video.is_none()
                                && detail.zoom.scale == 1.
                                && (detail.fullscreen || detail.scroll <= 0.),
                        );
                    }
                } else if let Some(detail) = &mut self.detail {
                    detail.finish_pull(frame, media, 0., true);
                }
                self.points.push((e.digit_id, e.abs));
                self.pinching |= self.points.len() > 1;
                self.start_press(cx, e.abs);
            }
            Hit::FingerMove(e) => {
                let Some(i) = self.points.iter().position(|p| p.0 == e.digit_id) else {
                    return;
                };
                let old = self.points[i].1;
                self.points[i].1 = e.abs;
                if (e.abs - e.abs_start).length() > selection::PRESS_SLOP {
                    self.selection.cancel(cx);
                }
                self.moved |= (e.abs - e.abs_start).length() >= AXIS_THRESHOLD;
                if let Some(detail) = &mut self.detail {
                    if self.points.len() == 2 {
                        let other = self.points[1 - i].1;
                        let factor = e.abs.distance(&other) / old.distance(&other).max(1.);
                        detail.zoom = detail.zoom.transform(
                            (old + other) * 0.5 - center,
                            (e.abs + other) * 0.5 - center,
                            factor,
                            media.size,
                        );
                    } else if !self.pinching && detail.zoom.scale > 1. {
                        detail.zoom =
                            detail
                                .zoom
                                .transform(old - center, e.abs - center, 1., media.size);
                    } else if !self.pinching
                        && !detail.pull.follow(detail.fullscreen, e.abs - e.abs_start)
                        && !detail.fullscreen
                        && e.device.is_touch()
                        && (e.abs.y - e.abs_start.y).abs() > (e.abs.x - e.abs_start.x).abs()
                    {
                        detail.scroll += old.y - e.abs.y;
                    }
                } else if i == 0
                    && e.device.is_touch()
                    && !self.selection.consumed
                    && self.chrome.drag(e.abs - e.abs_start, e.time)
                {
                    self.selection.cancel(cx);
                } else if !self.pinching
                    && e.device.is_touch()
                    && !self.chrome.drawer
                    && !self.chrome.filters
                {
                    self.scroll += old.y - e.abs.y;
                }
            }
            Hit::FingerUp(e) => {
                self.selection.cancel(cx);
                if !self.points.iter().any(|p| p.0 == e.digit_id) {
                    return;
                }
                let first = self.points.first().is_some_and(|p| p.0 == e.digit_id);
                self.points.retain(|p| p.0 != e.digit_id);
                if first && self.chrome.end_drag(Some(e.time)) {
                    if !self.chrome.filters {
                        self.completion.dismiss(cx, true);
                    }
                    self.area.redraw(cx);
                    return;
                }
                if self.pinching {
                    return;
                }
                if let Some(detail) = &mut self.detail {
                    if let Some(toggle) =
                        detail.finish_pull(frame, media, e.time - e.capture_time, e.cancelled)
                    {
                        if toggle {
                            detail.toggle_fullscreen();
                        }
                        self.area.redraw(cx);
                        return;
                    }
                }
                let delta = e.abs - e.abs_start;
                let was_drawer = self.chrome.drawer;
                let was_filters = self.chrome.filters;
                let tap = !self.moved && delta.length() < AXIS_THRESHOLD && e.is_over;
                if tap && self.viewer_action_tap(cx, frame, e.abs_start, e.abs) {
                    return;
                }
                if let Some(detail) = &mut self.detail {
                    let layout = layout.unwrap();
                    if tap
                        && detail
                            .retry_original
                            .is_some_and(|r| r.contains(e.abs) && r.contains(e.abs_start))
                    {
                        detail.retry_failed_original();
                    } else if tap
                        && self.welcome.appearance.shows(Section::Tags)
                        && !detail.fullscreen
                        && e.abs.y >= media.pos.y + media.size.y
                    {
                        detail.tap_tags(media, e.abs);
                    } else if tap && layout.toggle.contains(e.abs) {
                        detail.toggle_fullscreen();
                    } else if tap && layout.back.is_some_and(|r| r.contains(e.abs)) {
                        self.close(cx);
                    } else if tap && e.tap_count == 2 && media.contains(e.abs) {
                        detail.zoom = detail.zoom.double_tap(
                            &mut detail.fullscreen,
                            self.settings.double_tap,
                            e.abs - center,
                            media.size,
                        );
                    } else if !tap && detail.zoom.scale == 1. {
                        self.step(cx, swipe(delta, e.time - e.capture_time, frame.size.x));
                    }
                } else if tap && !self.selection.consumed && self.chrome_tap(cx, frame, e.abs) {
                    self.pointer_opened(was_drawer, was_filters);
                    if !self.chrome.filters {
                        self.completion.dismiss(cx, true);
                    }
                } else if tap && !self.selection.consumed && self.viewport.contains(e.abs) {
                    if let Some(index) = self.tile_at(e.abs) {
                        if self.trash.open {
                            self.trash.selected = Some(index);
                        } else if !self.selection.ids.is_empty()
                            || e.modifiers.control
                            || e.modifiers.logo
                            || e.modifiers.shift
                        {
                            self.selection.toggle(self.files[index].id.clone());
                        } else {
                            self.open(cx, index);
                        }
                    }
                }
            }
            _ => return,
        }
        self.area.redraw(cx);
    }

    fn animation_event(&mut self, cx: &mut Cx, event: &Event) {
        if matches!(event, Event::Timer(_) | Event::Pause | Event::Resume) {
            if let (Some(detail), Some(worker)) = (&mut self.detail, &self.worker) {
                match event {
                    Event::Pause => detail.paused = true,
                    Event::Resume => detail.paused = false,
                    _ if detail.timer.is_some_and(|t| t.is_event(event).is_some()) => {
                        detail.timer = None
                    }
                    _ => return,
                }
                detail.present(cx, worker);
                self.area.redraw(cx);
            }
        }
    }

    fn request(&mut self, cx: &Cx, req: Request) {
        let history_removal = matches!(&req, Request::RemoveHistory(..));
        if self
            .worker
            .get_or_insert_with(|| Worker::start(cx))
            .send
            .send(req)
            .is_err()
        {
            self.trash.running = false;
            self.settings.pending = 0;
            self.welcome.disconnected();
            self.bulk.running = false;
            if history_removal {
                self.history_removal_unavailable();
            }
            self.error = Some("Library unavailable. Restart GoonCave.".into());
        }
    }
}
impl Widget for Gallery {
    fn handle_event(&mut self, cx: &mut Cx, event: &Event, _scope: &mut Scope) {
        #[cfg(target_os = "ios")]
        if matches!(event, Event::Startup) && self.worker.is_none() {
            self.worker = Some(Worker::start(cx));
        }
        #[cfg(any(target_os = "ios", target_os = "android"))]
        if matches!(event, Event::Resume) {
            self.request(cx, Request::ImportShared);
        }
        #[cfg(target_os = "android")]
        if matches!(event, Event::Signal) && android_runtime::take_shared_files_ready() {
            self.request(cx, Request::ImportShared);
        }

        self.update_tick(cx, event);
        if self.welcome_open() && !matches!(event, Event::Signal) {
            self.welcome_input(cx, event);
            return;
        }
        self.animation_event(cx, event);
        self.source_save_event(cx, event);
        self.backup_file_event(cx, event);
        self.storage_tick(cx, event);
        self.sync_tick(cx, event);
        self.file_sources_tick(cx, event);
        #[cfg(target_os = "linux")]
        if matches!(event, Event::Actions(actions) if actions.iter().any(|action| {
            action.downcast_ref::<RestartAfterUpdate>().is_some()
        })) {
            use makepad_widgets::makepad_platform::event::{QuitReason, QuitRequestedEvent};
            RESTART_AFTER_UPDATE.store(true, std::sync::atomic::Ordering::Relaxed);
            let quit = Event::QuitRequested(QuitRequestedEvent::new(QuitReason::App));
            self.viewer_action_event(cx, &quit);
            if matches!(quit, Event::QuitRequested(event) if !event.handled.get()) {
                cx.quit();
            }
            return;
        }
        self.viewer_action_event(cx, event);
        self.favorites_event(cx, event);
        self.post_favorite_event(cx, event);
        self.read_event(cx, event);
        self.subscription_event(cx, event);
        self.history_selection_event(cx, event);
        self.site_refresh_event(cx, event);
        if self.following.open && !matches!(event, Event::Signal) {
            self.following_input(cx, event);
            return;
        }
        if self.accounts.open && !matches!(event, Event::Signal) {
            self.accounts_input(cx, event);
            return;
        }
        if self.tag_menu_open() && !matches!(event, Event::Signal | Event::Timer(_)) {
            self.tag_menu_input(cx, event);
            return;
        }
        if self.explore.open && !matches!(event, Event::Signal | Event::Timer(_)) {
            self.explore_input(cx, event);
            return;
        }
        if (self.trash.confirm.is_some() || self.removing_tag()) && !matches!(event, Event::Signal)
        {
            self.confirm_input(cx, event);
            return;
        }
        if self.settings.open && !matches!(event, Event::Signal) {
            if self.settings.appearance {
                self.welcome_input(cx, event);
            } else if self.settings.shortcuts.open {
                self.shortcuts_input(cx, event);
            } else if self.settings.report.open {
                self.report_input(cx, event);
            } else if self.settings.file_sources.open {
                self.file_sources_input(cx, event);
            } else if self.settings.backup.open {
                self.backup_input(cx, event);
            } else if self.settings.matching.open {
                self.settings_matching_input(cx, event);
            } else if self.settings.extra {
                self.settings_extra_input(cx, event);
            } else {
                self.settings_root_input(cx, event);
            }
            return;
        }
        if self.trash.running && !matches!(event, Event::Signal) {
            return;
        }
        if self.chrome.wave_frame.is_event(event).is_some()
            || self.selection.frame.is_event(event).is_some()
        {
            self.area.redraw(cx);
        }
        if self.detail.as_ref().is_some_and(|d| d.pull.redraws(event)) {
            self.area.redraw(cx);
        }
        if matches!(event, Event::Pause | Event::FingerCancel(_)) {
            if let Some(detail) = &mut self.detail {
                let frame = self.area.rect(cx);
                let media = detail.layout(frame, &self.files[detail.index]).media;
                detail.finish_pull(frame, media, 0., true);
            }
            self.chrome.end_drag(None);
            self.completion.cancel_drag();
            self.points.clear();
            self.area.redraw(cx);
        }
        self.hold_event(cx, event);
        match event {
            Event::Signal => {
                let mut imported = false;
                {
                    while let Some((worker, reply)) = self
                        .worker
                        .as_ref()
                        .and_then(|w| w.next_reply(self.revision).map(|r| (w, r)))
                    {
                        match reply {
                            Reply::SiteRefresh(result) => self.site_refresh_reply(cx, *result),
                            Reply::PostVote(reply) => self.post_vote_reply(cx, *reply),
                            Reply::PostFavorite(reply) => self.post_favorite_reply(cx, *reply),
                            Reply::FavoritesStarted => self.favorites_started(cx),
                            Reply::Favorites(result) => self.favorites_reply(cx, *result),
                            Reply::EditedBlacklist(id, result) => {
                                self.blacklist_reply(cx, id, *result)
                            }
                            Reply::Following(id, result) => self.following_reply(cx, id, *result),
                            Reply::FollowingCover(id, url, result) => {
                                self.following_cover_reply(cx, id, url, result)
                            }
                            Reply::Accounts(id, result) => self.accounts_reply(cx, id, *result),
                            Reply::Appearance(result) => self.welcome.appearance_reply(result),
                            Reply::Saved(result) if self.welcome.pending.is_some() => {
                                self.welcome_saved(cx, result)
                            }
                            Reply::Saved(result) => self.settings.saved.push(result),
                            Reply::TrashSetting(result) => match result {
                                Ok(enabled) => self.trash.enabled = Some(enabled),
                                Err(message) => {
                                    self.notices.push_back(imports::Notice::Error(message))
                                }
                            },
                            Reply::TrashChanged(result) => self.trash.result = Some(result),
                            Reply::TrashPurged => self.trash.refresh = self.trash.open,
                            Reply::TagChanged(generation, result) => {
                                if result.is_ok() && !self.query.tags.is_empty() {
                                    self.refresh = true;
                                }
                                if let Some(d) =
                                    self.detail.as_mut().filter(|d| d.generation == generation)
                                {
                                    d.editor.pending = false;
                                    d.editor.updated = d.editor.refreshing && result.is_ok();
                                    d.editor.refreshing = false;
                                    match result {
                                        Ok(panel) => d.tags = Some(Ok(panel)),
                                        Err(e) => d.editor.error = Some(e),
                                    }
                                } else if let Err(e) = result {
                                    self.notices.push_back(imports::Notice::Error(e));
                                }
                            }
                            Reply::TagAdded(generation, text, result) => {
                                if result.is_ok() && !self.query.tags.is_empty() {
                                    self.refresh = true;
                                }
                                if let Some(d) =
                                    self.detail.as_mut().filter(|d| d.generation == generation)
                                {
                                    d.editor.pending = false;
                                    match result {
                                        Ok(()) => {
                                            d.editor.clear = Some(text);
                                            if let Err(e) = worker.send.send(Request::Tags(
                                                generation,
                                                self.files[d.index].id.clone(),
                                            )) {
                                                d.editor.error = Some(e.to_string());
                                            }
                                        }
                                        Err(e) => d.editor.error = Some(e),
                                    }
                                } else if let Err(e) = result {
                                    self.notices.push_back(imports::Notice::Error(e));
                                }
                            }
                            Reply::Tags(generation, result) => {
                                if let Some(detail) =
                                    self.detail.as_mut().filter(|d| d.generation == generation)
                                {
                                    detail.tags = Some(result);
                                }
                            }
                            Reply::Suggestions(revision, result) => {
                                self.completion.receive(revision, result);
                            }
                            Reply::Edited((report, votes)) => {
                                if !votes.is_empty() {
                                    for file in self.files.iter_mut().chain(
                                        self.explore.local_history.library.iter_mut().flatten(),
                                    ) {
                                        if let Some(values) = votes.get(&file.id) {
                                            values.apply(file);
                                        }
                                    }
                                    self.update_viewer_info(cx);
                                }
                                self.bulk.running = false;
                                self.notices.push_back(report);
                                if !self.query.tags.is_empty() || self.query.order == Order::Stars {
                                    self.refresh = true;
                                }
                            }
                            #[cfg(any(target_os = "ios", target_os = "android"))]
                            Reply::SharedImported(result) => match result {
                                Ok((changed, messages)) => {
                                    imported |= changed;
                                    self.notices.extend(messages);
                                }
                                Err(error) => self.notices.push_back(imports::Notice::Error(
                                    format!("Shared files were not added: {error}"),
                                )),
                            },
                            Reply::Imported(result) => {
                                self.importing.pop_front();
                                match result {
                                    Ok((changed, messages)) => {
                                        imported |= changed;
                                        self.notices.extend(messages);
                                    }
                                    Err(e) => self.notices.push_back(imports::Notice::Error(
                                        format!("Files were not added: {e}"),
                                    )),
                                }
                            }
                            Reply::MatchingImages(token, result) => {
                                self.matching_reply(cx, token, result)
                            }
                            Reply::Tagging(result) => self.tagging_reply(cx, result),
                            Reply::QualityProgress(result) => {
                                self.settings.quality_busy = false;
                                if self.settings.open
                                    && self.settings.extra
                                    && self.settings.debug_info
                                    && self.settings.keep_best_quality
                                {
                                    self.settings.quality = Some(result);
                                    self.area.redraw(cx);
                                }
                            }
                            Reply::CacheUsage(result) => {
                                if self.settings.debug_info {
                                    self.settings.cache_usage = Some(result);
                                    self.area.redraw(cx);
                                }
                            }
                            Reply::Recent(list) => self.explore.recent = list,
                            Reply::HistoryFile(generation, token, result) => {
                                self.local_history_file_reply(cx, generation, token, result);
                            }
                            #[cfg(any(target_os = "android", target_os = "ios"))]
                            Reply::ShareFinished(result) => {
                                self.saving_source = None;
                                if let Err(message) = result {
                                    self.notices.push_back(imports::Notice::Error(message));
                                }
                            }
                            Reply::SourceSaved(result) => self.notices.push_back(match result {
                                Ok(()) => imports::Notice::Success("File saved".into()),
                                Err(error) => imports::Notice::Error(error),
                            }),
                            Reply::Sources(id, scan, report) => {
                                self.source_reply(cx, id, scan, *report)
                            }
                            Reply::FileKeep(generation, result) => {
                                if let Some(detail) =
                                    self.detail.as_mut().filter(|d| d.generation == generation)
                                {
                                    match result {
                                        Ok(value) => detail.kept = Some(value.kept),
                                        Err(error) => {
                                            self.notices.push_back(imports::Notice::Error(format!(
                                                "Could not read whether this file is kept: {error}"
                                            )))
                                        }
                                    }
                                }
                            }
                            Reply::Kept(sha, result) => self.keep_reply(cx, sha, result),
                            Reply::ViewerStar(id, result) => self.viewer_star_reply(cx, id, result),
                            Reply::ViewerDeleted(sha, result) => {
                                self.viewer_delete_reply(cx, sha, result)
                            }
                            reply @ (Reply::SubscriptionCount(..)
                            | Reply::ExploreSites(..)
                            | Reply::ExplorePage(..)
                            | Reply::ExploreGalleryFavorites(..)
                            | Reply::Pool(..)
                            | Reply::ExploreRelations(..)
                            | Reply::RelatedThumb(..)
                            | Reply::ExploreTags(..)
                            | Reply::ExploreText(..)
                            | Reply::ExploreComments(..)
                            | Reply::ExploreDetailMedia(..)
                            | Reply::ExploreThumb(..)) => self.explore_reply(cx, reply),
                            Reply::Subscriptions(tags, searches, message) => {
                                self.saved_searches = searches;
                                self.subscriptions = tags;
                                if let Some(message) = message {
                                    self.notices.push_back(imports::Notice::Success(message));
                                }
                            }
                            Reply::Blacklist(tags, changed, message) => {
                                self.blacklist = tags.into_iter().collect();
                                self.refresh |= changed;
                                if let Some(message) = message {
                                    self.notices.push_back(imports::Notice::Success(message));
                                }
                            }
                            Reply::HistoryRemoved(generation, keys, error) => {
                                self.history_removed(cx, generation, keys, error)
                            }
                            Reply::Notice(message) => {
                                self.notices.push_back(imports::Notice::Error(message))
                            }
                            Reply::UpdateChecked(update, dismissed) => {
                                self.update_checked(cx, update, dismissed)
                            }
                            Reply::UpdateInstalled(result) => self.update_installed(cx, result),
                            Reply::LibrarySyncStopped => self.library_sync_stopped(cx),
                            Reply::Backup(result) => self.backup_reply(cx, result),
                            Reply::OriginalSettings(result) => self.storage_reply(cx, result),
                            Reply::Shortcuts(token, result) => {
                                self.shortcuts_reply(cx, token, result)
                            }
                            Reply::IssueReport(token, result) => {
                                self.report_reply(cx, token, result)
                            }
                            Reply::FileSources(token, result) => {
                                self.file_sources_reply(cx, token, result)
                            }
                            Reply::DeviceSync(token, result, changed) => {
                                self.sync_reply(cx, token, result, changed)
                            }
                            Reply::Indexed => self.updated = true,
                            Reply::ScanDone(changed) => {
                                self.scanning = false;
                                self.updated |= changed;
                            }
                            Reply::Preferences(prefs) => {
                                self.viewer_actions.keep_all = prefs.keep_all;
                                self.favorites.has_sites = prefs.has_sites;
                                self.settings.statistics = prefs.statistics;
                                self.settings.tracking = prefs.read_tracking_enabled;
                                self.settings.fullscreen_actions = prefs.fullscreen_actions;
                                self.settings.pull_fullscreen = prefs.pull_fullscreen;
                                self.settings.double_tap = prefs.double_tap;
                                self.explore_stack_duplicates = prefs.explore_stack_duplicates;
                                self.settings.keep_best_quality = prefs.keep_best_quality;
                                self.settings.delete_added_photos = prefs.delete_added_photos;
                                self.settings.debug_info = prefs.debug_info;
                                self.settings.cache_limit = prefs.cache_limit_gb;
                                self.settings.video_skip = prefs.video_skip_seconds;
                                self.post_favorites.auto_vote = prefs.auto_vote_on_favorite;
                                self.blacklist = prefs.blacklist.tags.into_iter().collect();
                                if !self.ready {
                                    self.shortcuts_request(cx, settings::shortcuts::Job::Read);
                                    self.scanning = true;
                                    if self.query.order == Order::Newest {
                                        self.query.order = prefs.order;
                                    }
                                }
                                self.ready = true;
                                self.max_columns = prefs.max_grid_columns;
                                self.stars_enabled = prefs.stars_enabled;
                                self.grid = None;
                            }
                            Reply::Page(_, result) => {
                                let page = match result {
                                    Ok(page) => page,
                                    Err(error) => {
                                        self.loading = false;
                                        self.page_mode = PageMode::Append;
                                        self.error = Some(error);
                                        self.area.redraw(cx);
                                        continue;
                                    }
                                };
                                let mode = std::mem::take(&mut self.page_mode);
                                if mode == PageMode::Imported {
                                    // Thumbnail replies still in flight refer to the old tile indices.
                                    self.revision = self.revision.wrapping_add(1);
                                    self.pending.clear();
                                    self.images.retain(|_, image| image.is_some());
                                    self.scroll = 0.;
                                }
                                let library = self
                                    .explore
                                    .local_history
                                    .library
                                    .as_mut()
                                    .unwrap_or(&mut self.files);
                                self.total =
                                    Some(if page.files.is_empty() && mode != PageMode::Imported {
                                        library.len()
                                    } else {
                                        page.total
                                    });
                                self.refresh = mode.apply(library, page.files);
                                self.selection.reconcile(library);
                                self.loading = false;
                                self.grid = None;
                            }
                            Reply::OriginalPath(generation, result) => {
                                if let Some(detail) =
                                    self.detail.as_mut().filter(|d| d.generation == generation)
                                {
                                    match result {
                                        Ok(path) => {
                                            self.request(cx, Request::Original(generation, path))
                                        }
                                        Err(error) => {
                                            detail.failed = true;
                                            detail.original_error = Some(error);
                                            self.original_loading = None;
                                        }
                                    }
                                }
                            }
                            Reply::Video(generation, path) => {
                                if self.original_loading == Some(generation) {
                                    self.original_loading = None;
                                }
                                if let Some(detail) =
                                    self.detail.as_mut().filter(|d| d.generation == generation)
                                {
                                    detail.video = Some(path);
                                }
                            }
                            Reply::Motion(generation, result) => {
                                if self.original_loading == Some(generation) {
                                    self.original_loading = None;
                                }
                                if let Some(detail) =
                                    self.detail.as_mut().filter(|d| d.generation == generation)
                                {
                                    match result {
                                        Ok(frame) => {
                                            detail.buffered = frame;
                                            detail.present(cx, worker);
                                        }
                                        Err(e) => {
                                            gooncave_core::eprintln!(
                                                "[developer] Cannot play animation: {e}"
                                            );
                                            detail.image = None;
                                            detail.failed = true;
                                        }
                                    }
                                }
                            }
                            Reply::Original(generation, result) => {
                                if self.original_loading == Some(generation) {
                                    self.original_loading = None;
                                }
                                if let Some(detail) =
                                    self.detail.as_mut().filter(|d| d.generation == generation)
                                {
                                    match result {
                                        Ok(data) => {
                                            let size = dvec2(data.width as f64, data.height as f64);
                                            detail.image = Some((data.into_new_texture(cx), size));
                                        }
                                        Err(e) => {
                                            gooncave_core::eprintln!(
                                                "[developer] Cannot display original: {e}"
                                            );
                                            detail.failed = true;
                                        }
                                    }
                                }
                            }
                            Reply::Error(e) => {
                                self.error = Some(e);
                                self.scanning = false;
                            }
                            Reply::Thumb(_, i, image) => {
                                self.pending.remove(&i);
                                let texture = match image {
                                    Ok(data) => Some(data.into_new_texture(cx)),
                                    Err(e) => {
                                        gooncave_core::eprintln!(
                                            "[developer] Thumbnail unavailable: {e}"
                                        );
                                        None
                                    }
                                };
                                let library = self
                                    .explore
                                    .local_history
                                    .library
                                    .as_ref()
                                    .unwrap_or(&self.files);
                                if let Some(file) = library.get(i) {
                                    self.images.insert(file.sha256.clone(), texture);
                                }
                            }
                        }
                        self.area.redraw(cx);
                    }
                }
                if imported && self.main_page() {
                    let mut query = self.query.clone();
                    query.order = Order::Newest;
                    self.reload(cx, query, PageMode::Imported);
                } else {
                    self.updated |= imported;
                }
            }
            Event::Scroll(e) if self.completion.scroll_at(e.abs, e.scroll.y) => {
                e.handled_y.set(true);
                self.area.redraw(cx);
            }
            Event::MouseMove(e) if self.completion.hover(e.abs) => self.area.redraw(cx),
            _ if self.bulk.adding.is_some() => self.prompt_input(cx, event),
            Event::Scroll(e) if !self.chrome.drawer && !self.chrome.filters => {
                if let Some(detail) = &mut self.detail {
                    let rect = detail
                        .layout(self.area.rect(cx), &self.files[detail.index])
                        .media;
                    if !detail.fullscreen && detail.zoom.scale == 1. && !e.modifiers.control {
                        detail.scroll += e.scroll.y;
                    } else {
                        detail.zoom = detail.zoom.wheel(
                            e.scroll.y,
                            e.abs - rect.pos - rect.size * 0.5,
                            rect.size,
                        );
                    }
                } else {
                    self.scroll += e.scroll.y;
                }
                self.area.redraw(cx);
            }
            Event::KeyDown(e)
                if self.detail.is_some()
                    && e.key_code != KeyCode::Escape
                    && !cx.has_key_focus(self.area) => {}
            Event::KeyDown(e) if self.detail.is_some() => {
                if self.viewer_action_key(cx, e) {
                    return;
                }
                if !e.is_repeat
                    && matches!(e.key_code, KeyCode::ReturnKey | KeyCode::NumpadEnter)
                    && self.detail.as_ref().is_some_and(|detail| detail.failed)
                {
                    if let Some(detail) = &mut self.detail {
                        detail.retry_failed_original();
                    }
                } else {
                    use settings::shortcuts::{Context, ShortcutAction};
                    match self.shortcut_action(e, Context::Detail) {
                        Some(ShortcutAction::Close) => self.leave_detail(cx),
                        Some(ShortcutAction::Fullscreen) if !e.is_repeat => {
                            if let Some(detail) = &mut self.detail {
                                detail.toggle_fullscreen();
                            }
                        }
                        Some(ShortcutAction::Prev) => self.step(cx, -1),
                        Some(ShortcutAction::Next) => self.step(cx, 1),
                        _ => return,
                    }
                }
                self.area.redraw(cx);
            }
            _ => self.input(cx, event),
        }
    }
    fn draw_walk(&mut self, cx: &mut Cx2d, _scope: &mut Scope, walk: Walk) -> DrawStep {
        cx.begin_turtle(walk, Layout::default());
        let frame = cx.turtle().rect();
        self.draw_page(cx, frame);
        self.draw_update_dialog(cx, frame);
        cx.end_turtle_with_area(&mut self.area);
        DrawStep::done()
    }
}

impl Gallery {
    fn draw_page(&mut self, cx: &mut Cx2d, frame: Rect) {
        if self.worker.is_none() {
            self.worker = Some(Worker::start(cx));
        }
        self.chrome.wave_frame = NextFrame::default();
        if self.welcome_open() {
            if self.ready {
                self.draw_welcome(cx, frame);
            }
            return;
        }
        if self.settings.open {
            let colors = self.palette();
            let previous = self.focus_pill.color;
            self.focus_pill.color = Vec4f::from_u32(colors.ring);
            self.surface.color = Vec4f::from_u32(colors.page);
            self.surface.draw_abs(cx, frame);
            if self.settings.appearance {
                self.draw_settings_appearance(cx, frame);
            } else if self.settings.shortcuts.open {
                self.draw_settings_shortcuts(cx, frame);
            } else if self.settings.report.open {
                self.draw_settings_report(cx, frame);
            } else if self.settings.file_sources.open {
                self.draw_settings_file_sources(cx, frame);
            } else if self.settings.backup.open {
                self.draw_settings_backup(cx, frame);
            } else if self.settings.matching.open {
                self.draw_settings_matching(cx, frame);
            } else if self.settings.extra {
                self.draw_settings_extra(cx, frame);
            } else {
                self.draw_settings_root(cx, frame);
            }
            self.focus_pill.color = previous;
            return;
        }
        if self.following.open {
            self.draw_following(cx, frame);
            self.draw_notice(cx, frame);
            return;
        }
        if self.accounts.open {
            self.draw_accounts(cx, frame);
            self.draw_notice(cx, frame);
            return;
        }
        let colors = self.palette();
        let previous = (
            self.info_title.color,
            self.info_label.color,
            self.info_value.color,
            self.empty_label.color,
            self.message.color,
        );
        if self.explore.detail.is_some() || self.detail.is_some() {
            self.explore_menu_surface.color = Vec4f::from_u32(colors.popover);
            let edge = Vec4f::from_u32(colors.outline);
            self.explore_menu_surface.draw_vars.set_dyn_instance(
                cx,
                id!(outline),
                &[edge.x, edge.y, edge.z, edge.w],
            );
            self.info_title.color = Vec4f::from_u32(colors.foreground);
            self.info_label.color = self.info_title.color;
            self.empty_label.color = self.info_title.color;
            self.info_value.color = Vec4f::from_u32(colors.muted_foreground);
            self.message.color = self.info_value.color;
        }
        if self.explore.open {
            self.draw_explore(cx, frame);
            if self.local_history_delete_undo_visible() {
                self.draw_viewer_actions(cx, frame);
            }
            (
                self.info_title.color,
                self.info_label.color,
                self.info_value.color,
                self.empty_label.color,
                self.message.color,
            ) = previous;
            return;
        }
        if let Some(detail) = &mut self.detail {
            let video = detail.video.is_some();
            let layout = detail.layout(frame, &self.files[detail.index]);
            layout.draw_background(
                cx,
                frame,
                colors,
                &mut self.surface,
                &mut self.account_card_surface,
            );
            if !detail.fullscreen {
                detail.scroll = detail.offset(
                    frame,
                    detail
                        .layout_unscrolled(frame, &self.files[detail.index])
                        .media,
                );
                let mut pos = layout.media.pos + dvec2(0., layout.media.size.y + 16.);
                detail.tags_height = if self.welcome.appearance.shows(Section::Tags) {
                    tags::draw(
                        cx,
                        colors,
                        detail.tags.as_ref(),
                        &mut detail.editor,
                        &self.blacklist,
                        &mut self.ban_icon,
                        &self.subscriptions,
                        &mut self.user_round_icon,
                        &mut self.pencil_icon,
                        &mut self.refresh_icon,
                        tags::Form::new(layout.media),
                        &mut self.empty_label,
                        pos,
                        layout.media.size.x,
                        &mut self.info_title,
                        &mut self.info_label,
                        &mut self.info_value,
                        &mut self.capsule,
                    )
                } else {
                    0.
                };
                if !detail.info.is_empty() {
                    pos.y += detail.tags_height;
                    self.info_title
                        .draw_abs(cx, pos + dvec2(0., 4.), "FILE INFO");
                    pos.y += 37.4;
                    for (label, value) in &detail.info {
                        self.info_label.draw_abs(cx, pos, label);
                        let width = self
                            .info_label
                            .layout(cx, 0., 0., None, false, Align::default(), label)
                            .size_in_lpxs
                            .width;
                        self.info_value
                            .draw_abs(cx, pos + dvec2(width as f64 + 4., 0.), value);
                        pos.y += 20.;
                    }
                }
            }
            if video {
                self.surface.color = Vec4f::from_u32(0x000000ff);
                self.surface.draw_abs(cx, layout.media);
            } else if let Some((texture, size)) = &detail.image {
                self.picture.draw_vars.set_texture(0, texture);
                let fitted = detail.zoom.fit(layout.media, *size);
                self.picture.border_radius =
                    if !detail.fullscreen && (fitted.size.x - layout.media.size.x).abs() < 0.5 {
                        8.
                    } else {
                        0.
                    };
                let (picture, moving) =
                    detail
                        .pull
                        .picture(cx, fitted, detail.fullscreen, frame.size.y);
                let clip = if moving { frame } else { layout.media };
                cx.begin_turtle(
                    Walk {
                        abs_pos: Some(clip.pos),
                        width: Size::Fixed(clip.size.x),
                        height: Size::Fixed(clip.size.y),
                        ..Default::default()
                    },
                    Layout::default(),
                );
                self.picture.draw_abs(cx, picture);
                cx.end_turtle();
            } else {
                let pos = layout.media.pos + dvec2(PADDING, HEADER_HEIGHT);
                detail.retry_original = None;
                if detail.failed {
                    let reason = detail.original_error.as_deref().unwrap_or(
                        "The file is on this device, but this viewer cannot show its format.",
                    );
                    let width = (layout.media.size.x - 48.).max(1.);
                    let lines = chrome::notice_lines(reason, width, |line| {
                        tags::measure(cx, &mut self.info_value, line)
                    });
                    let middle = layout.media.pos.x + layout.media.size.x * 0.5;
                    let content_height = 74. + lines.len() as f64 * 20.;
                    let top = layout.media.pos.y
                        + ((layout.media.size.y - content_height) * 0.5).max(24.);
                    let title = "This file could not be opened.";
                    let title_width = tags::measure(cx, &mut self.message, title);
                    self.message
                        .draw_abs(cx, dvec2(middle - title_width * 0.5, top), title);
                    for (i, line) in lines.iter().enumerate() {
                        let line_width = tags::measure(cx, &mut self.info_value, line);
                        self.info_value.draw_abs(
                            cx,
                            dvec2(middle - line_width * 0.5, top + 28. + i as f64 * 20.),
                            line,
                        );
                    }
                    let retry = Rect {
                        pos: dvec2(middle - 50., top + 38. + lines.len() as f64 * 20.),
                        size: dvec2(100., 36.),
                    };
                    let colors = self.palette();
                    self.pill(cx, retry, colors.button);
                    let ink = self.bar_text.color;
                    self.bar_text.color = Vec4f::from_u32(colors.foreground);
                    self.bar_text
                        .draw_abs(cx, retry.pos + dvec2(14., 10.), "Try again");
                    self.bar_text.color = ink;
                    self.detail.as_mut().unwrap().retry_original = Some(retry);
                } else {
                    self.message.draw_abs(cx, pos, "Loading…");
                    if self.original_loading != Some(detail.generation) {
                        let id = detail.file_id.clone();
                        let generation = detail.generation;
                        self.original_loading = Some(generation);
                        self.request(cx, Request::ResolveOriginal(generation, id));
                    }
                }
            }
            let mut overlay = video.then(|| self.begin_video_overlay(cx));
            self.draw_media_buttons(cx, layout);
            self.draw_viewer_actions(cx, frame);
            if self.detail.as_ref().is_some_and(|d| d.sources.is_some()) {
                self.draw_sources(cx, frame);
            } else if self.trash.busy() || self.removing_tag() {
                self.draw_confirmation(cx, frame);
            } else if self.tag_menu_open() {
                self.draw_tag_menu(cx, frame);
            }
            if let Some(overlay) = overlay.take() {
                self.end_video_overlay(
                    cx,
                    overlay,
                    frame,
                    layout,
                    self.video_library_actions(frame),
                );
            }
            self.draw_notice(cx, frame);
            (
                self.info_title.color,
                self.info_label.color,
                self.info_value.color,
                self.empty_label.color,
                self.message.color,
            ) = previous;
            return;
        }

        let rect = Rect {
            pos: frame.pos + dvec2(PADDING, HEADER_HEIGHT),
            size: frame.size - dvec2(PADDING * 2., HEADER_HEIGHT + PADDING),
        };
        let rect = if !self.trash.open {
            self.layout_filters(cx, frame)
        } else {
            rect
        };
        // Makepad's Sdf2d.box draws a radius twice the value passed to DrawImage.
        self.picture.border_radius = if self.trash.open { 0. } else { 8. };
        if self.grid_width != rect.size.x || self.grid.is_none() {
            if let Some(mut grid) = Grid::new(
                rect.size.x,
                GAP,
                if self.trash.open { 1 } else { self.max_columns },
            ) {
                for file in &self.files {
                    if self.trash.open {
                        grid.append_height(trash::ROW);
                    } else {
                        grid.append(file.thumb_path.as_ref().and(file.width.zip(file.height)));
                    }
                }
                self.grid = Some(grid);
                self.grid_width = rect.size.x;
            }
        }
        if self.updated && !self.trash.open && !self.loading && self.error.is_none() {
            self.updated = false;
            if self.files.len() < PAGE_SIZE {
                self.page_mode = PageMode::Scan;
                self.loading = true;
                self.request(cx, Request::Page(self.revision, self.query.clone(), 0));
            } else {
                self.refresh = true;
            }
        }
        let content_height = if self.files.is_empty() && !self.trash.open {
            328.
        } else {
            self.grid.as_ref().map_or(0., Grid::height) + 96.
        };
        let bottom = (content_height - rect.size.y).max(0.);
        self.scroll = self.scroll.clamp(0., bottom);
        let mut rect = rect;
        self.grid_scroll = if !self.trash.open {
            self.chrome.scroll_page(frame, &mut rect, self.scroll)
        } else {
            self.scroll
        };
        self.viewport = rect;
        let visible: Vec<_> = self
            .grid
            .iter()
            .flat_map(|grid| grid.visible(self.grid_scroll, self.grid_scroll + rect.size.y))
            .filter(|tile| !self.viewer_file_hidden(tile.index))
            .copied()
            .collect();
        if !self.trash.open {
            self.draw_selection_layer(cx, &visible)
        }
        cx.begin_turtle(
            Walk {
                abs_pos: Some(rect.pos),
                width: Size::Fixed(rect.size.x.max(0.)),
                height: Size::Fixed(rect.size.y.max(0.)),
                ..Default::default()
            },
            Layout::default(),
        );
        if self.grid.is_some() {
            if self.total.is_some() || self.error.is_some() {
                let hashes: HashSet<_> = visible
                    .iter()
                    .map(|t| self.files[t.index].sha256.as_str())
                    .collect();
                self.images.retain(|hash, _| hashes.contains(hash.as_str()));
            }
            let limit = visible.len();
            for tile in visible {
                let r = Rect {
                    pos: rect.pos + dvec2(tile.x, tile.y - self.grid_scroll),
                    size: dvec2(tile.width, tile.height),
                };
                let r = if self.trash.open {
                    self.draw_trash_row(cx, r, tile.index);
                    Rect {
                        pos: r.pos,
                        size: dvec2(trash::ROW, trash::ROW),
                    }
                } else {
                    r
                };
                if let Some(Some(image)) = self.images.get(&self.files[tile.index].sha256) {
                    draw_thumbnail(cx, &mut self.picture, image, r);
                } else {
                    self.placeholder.draw_abs(cx, r);
                    if let Some(name) = &self.files[tile.index].thumb_path {
                        if self.pending.len() < limit
                            && !self.images.contains_key(&self.files[tile.index].sha256)
                            && self.pending.insert(tile.index)
                        {
                            self.request(
                                cx,
                                Request::Thumb(self.revision, tile.index, name.clone()),
                            );
                        }
                    }
                }
                if !self.trash.open {
                    self.media_badge(cx, r, tile.index);
                }
                if !self.trash.open && self.selection.ids.contains(&self.files[tile.index].id) {
                    self.selected_check(cx, r, tile.index);
                } else if self.trash.selected == Some(tile.index) {
                    self.placeholder.draw_abs(
                        cx,
                        Rect {
                            pos: r.pos,
                            size: dvec2(36., 36.),
                        },
                    );
                    self.message.draw_abs(cx, r.pos + dvec2(8., 6.), "✓");
                }
            }
            if self.ready
                && self.error.is_none()
                && !self.loading
                && !self.refresh
                && (self.total.is_none() || self.scroll >= bottom)
                && self.total.is_none_or(|n| self.files.len() < n)
            {
                self.loading = true;
                self.request(
                    cx,
                    if self.trash.open {
                        Request::TrashPage(self.revision, self.files.len())
                    } else {
                        Request::Page(self.revision, self.query.clone(), self.files.len())
                    },
                );
            }
        }
        if self.files.is_empty() && !self.trash.open {
            let old_text = self.empty_text.color;
            self.empty_text.color = Vec4f::from_u32(self.palette().muted_foreground);
            self.draw_empty(cx, rect, frame);
            self.empty_text.color = old_text;
        } else if let Some(e) = &self.error {
            self.message.draw_abs(cx, rect.pos, e);
        } else if self.files.is_empty() && self.trash.open {
            self.message.draw_abs(
                cx,
                rect.pos,
                if self.loading {
                    "Loading…"
                } else {
                    "The trash is empty."
                },
            );
        }

        cx.end_turtle();
        if !self.trash.open {
            self.chrome_draw(cx, frame);
            self.draw_viewer_actions(cx, frame);
            if let Some(adding) = self.bulk.adding {
                self.draw_prompt(cx, frame, adding);
            }
        }
        if self.trash.open {
            self.draw_notice(cx, frame);
        }
        if self.trash.busy() {
            self.draw_confirmation(cx, frame);
        }
    }
}
