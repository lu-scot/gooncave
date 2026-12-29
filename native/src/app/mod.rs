use crate::appearance::Section;
mod accounts;
#[cfg(any(target_os = "android", test))]
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
mod android_background;
#[cfg(target_os = "android")]
mod android_runtime;
mod animation;
#[cfg(any(target_os = "android", test))]
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
mod app_lock;
mod bulk;
mod chrome;
mod device_transition;
mod explore;
mod following;
mod grid_motion;
mod imports;
mod info;
mod library_navigation;
mod library_sections;
mod library_video;
mod nav_arrows;
mod network;
mod page_motion;
mod picture;
#[cfg(target_os = "android")]
mod playback;
mod search;
mod selection;
mod settings;
mod setup_hint;
#[cfg(target_os = "android")]
mod sound;
mod sources;
#[cfg(target_os = "linux")]
pub(crate) mod system_appearance;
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
    masonry::{Grid, Tile},
    query::{Order, Query},
    viewer::{swipe, FullscreenPull, MediaLayout, Zoom, AXIS_THRESHOLD},
};
use gooncave_core::device_preferences::VideoSound;
use makepad_widgets::*;
use std::collections::{HashMap, HashSet};
use worker::{LibraryRead, OriginalTarget, Reply, Request, Worker};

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
    #[cfg(target_os = "linux")]
    network::watch_during(main);
    #[cfg(not(target_os = "linux"))]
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
    let ui_face = #(if cfg!(target_os = "linux")
        && std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|desktop| {
            desktop.split(':').any(|name| name.eq_ignore_ascii_case("GNOME"))
        })
    { "Adwaita Sans" } else { "system-ui" })
    let regular = FontFamily{
        preferred := FontMember{system:ui_face weight:400.0}
        system_fallback := FontMember{system:"system-ui" weight:400.0}
        latin := FontMember{res:crate_resource("makepad_widgets:resources/IBMPlexSans-Text.ttf")}
    }
    let italic = FontFamily{
        preferred := FontMember{system:ui_face weight:400.0 italic:true}
        system_fallback := FontMember{system:"system-ui" weight:400.0 italic:true}
        latin := FontMember{res:crate_resource("makepad_widgets:resources/IBMPlexSans-Italic.ttf")}
    }
    let medium = FontFamily{
        preferred := FontMember{system:ui_face weight:500.0}
        system_fallback := FontMember{system:"system-ui" weight:500.0}
        latin := FontMember{res:crate_resource("makepad_widgets:resources/IBMPlexSans-Text.ttf")}
    }
    let semibold = FontFamily{
        preferred := FontMember{system:ui_face weight:600.0}
        system_fallback := FontMember{system:"system-ui" weight:600.0}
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
        offline_icon +: {svg:crate_resource("self:resources/gallery/WifiOff.svg")}
        lock_icon +: {svg:crate_resource("self:resources/gallery/Lock.svg")}
        lock_key_icon +: {svg:crate_resource("self:resources/gallery/KeyRound.svg")}
        lock_biometric_icon +: {svg:crate_resource("self:resources/gallery/ScanFace.svg")}
        lock_delete_icon +: {svg:crate_resource("self:resources/gallery/Delete.svg")}
        lock_heading +: {text_style:theme.font_bold{font_family:semibold font_size:15}}
        lock_digit +: {text_style:theme.font_regular{font_family:regular font_size:21}}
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
        page_fade +: {opacity: instance(1.0) pixel:fn(){
            return self.image.sample(self.pos*self.scale)*self.opacity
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
        nav_shade +: {pixel:fn(){
            return vec4(0.0,0.0,0.0,mix(self.color.x,self.color.y,self.pos.x))
        }}
        nav_glyph +: {color:#xffffff text_style:theme.font_regular{font_family:regular font_size:33}}
        placeholder +: {color:#x222222}
        tile_card +: {color:#x222222 pixel:fn(){
            let sdf=Sdf2d.viewport(self.pos*self.rect_size)
            sdf.box(0.0,0.0,self.rect_size.x,self.rect_size.y,8.0)
            sdf.fill(self.color)
            return sdf.result
        }}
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
                    app_controls := View{
                        width: Fill height: Fill flow: Overlay
                        event_order: EventOrder.Up
                        clip_y: #(!cfg!(target_os = "android"))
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
                        }
                        playback := View{ visible:false width:Fill height:Fill player := VideoPlayer{visible:false} }
                        window_strip := View{
                            visible: false width: Fill height: 44 flow: Right
                            window_left := View{width: 64 height: Fill}
                            View{width: Fill height: Fill}
                            window_keys := View{
                                width: 124 height: Fill flow: Right align: Align{y: 0.5} padding: Inset{right: 8}
                                window_min := DesktopButton{width: 36 height: 32 draw_bg.button_type: DesktopButtonType.WindowsMin}
                                window_max := DesktopButton{width: 36 height: 32 draw_bg.button_type: DesktopButtonType.WindowsMax}
                                window_close := DesktopButton{width: 36 height: 32 draw_bg.button_type: DesktopButtonType.WindowsClose}
                            }
                        }
                    }
                }
            }
        }
    }
}

#[derive(Script, ScriptHook)]
pub struct App {
    #[live]
    ui: WidgetRef,
    #[cfg(target_os = "linux")]
    #[rust]
    window_media_fullscreen: bool,
    #[cfg(target_os = "android")]
    #[rust]
    window_background: Option<u32>,
    #[cfg(target_os = "android")]
    #[rust]
    android_lock: app_lock::Controller,
    #[rust]
    playing: Option<(bool, usize)>,
    #[rust]
    playback_rect: Option<Rect>,
    #[rust]
    playback_margin: f64,
    #[rust]
    playback_bottom_inset: f64,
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

fn apply_video_sound(cx: &mut Cx, player: &VideoPlayerRef, sound: VideoSound) {
    player.set_volume(cx, sound.volume);
    player.set_muted(cx, sound.muted);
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
        if submit {
            gallery.completion.dismiss(cx, true);
            gallery.submit_library_search(cx, input.text().trim(), true, false);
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

fn reconcile_video_playback(cx: &mut Cx, player: &VideoPlayerRef, covered: bool) {
    // Makepad resumes its Video independently of the controls and view visibility.
    let video = player.video(cx);
    if covered || !player.is_playing() {
        video.pause_playback(cx);
    } else {
        video.resume_playback(cx);
    }
}

#[test]
fn new_video_prepares_with_saved_sound_even_if_volume_is_explicitly_zero() {
    let mut cx = Cx::new(Box::new(|_, _| {}));
    for (sound, effective_volume) in [
        (
            VideoSound {
                volume: 0.35,
                muted: true,
            },
            0.0,
        ),
        (
            VideoSound {
                volume: 0.0,
                muted: false,
            },
            0.0,
        ),
        (
            VideoSound {
                volume: 0.35,
                muted: false,
            },
            0.35,
        ),
    ] {
        let widget = cx.with_vm(|vm| {
            makepad_widgets::script_mod(vm);
            let value = script_eval!(vm, { use mod.widgets.* VideoPlayer{} });
            WidgetRef::script_from_value(vm, value)
        });
        let player = widget.as_video_player();
        apply_video_sound(&mut cx, &player, sound);
        assert_eq!(player.is_muted(), sound.muted);
        assert_eq!(player.volume(), sound.volume);

        player.open(&mut cx, "/fixture.mp4");
        let operations = cx.take_platform_ops();
        let prepare = operations
            .iter()
            .position(|op| matches!(op, CxOsOp::PrepareVideoPlayback(..)))
            .unwrap();
        assert!(matches!(
            operations.get(prepare + 1),
            Some(CxOsOp::SetVideoVolume(_, volume)) if *volume == effective_volume
        ));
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
    reconcile_video_playback(&mut cx, &player, false);
    assert!(player.video(&mut cx).is_playing());

    reconcile_video_playback(&mut cx, &player, true);
    assert!(player.is_playing(), "the lock preserves playback intent");
    assert!(player.video(&mut cx).is_paused());
    reconcile_video_playback(&mut cx, &player, false);
    assert!(player.video(&mut cx).is_playing());

    player.pause(&mut cx);
    widget.handle_event(&mut cx, &Event::Pause, &mut Scope::empty());
    widget.handle_event(&mut cx, &Event::Resume, &mut Scope::empty());
    reconcile_video_playback(&mut cx, &player, false);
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
        #[cfg(target_os = "linux")]
        if system_appearance::wayland_only() {
            if matches!(event, Event::Startup) {
                self.ui.view(cx, ids!(window_strip)).set_visible(cx, true);
                let rail = self.ui.widget(cx, ids!(window_strip));
                let clients = vec![
                    self.ui.widget(cx, ids!(window_left)),
                    self.ui.widget(cx, ids!(window_keys)),
                ];
                self.ui.window(cx, ids!(main_window)).set_drag_region(cx, Some((rail, clients)));
            }
            if matches!(event, Event::Draw(_)) {
                let gallery = self.ui.widget(cx, ids!(gallery));
                let fullscreen = gallery.borrow::<Gallery>().is_some_and(|gallery| {
                    !gallery.welcome_open()
                        && !gallery.settings.open
                        && !gallery.following.open
                        && !gallery.accounts.open
                        && if gallery.explore.open {
                            gallery.explore.detail.as_ref().is_some_and(|d| d.fullscreen)
                        } else {
                            gallery.detail.as_ref().is_some_and(|d| d.fullscreen)
                        }
                });
                if self.window_media_fullscreen != fullscreen {
                    self.window_media_fullscreen = fullscreen;
                    self.ui.view(cx, ids!(window_keys)).set_visible(cx, !fullscreen);
                    let clients = if fullscreen {
                        vec![self.ui.widget(cx, ids!(window_strip))]
                    } else {
                        vec![self.ui.widget(cx, ids!(window_left)), self.ui.widget(cx, ids!(window_keys))]
                    };
                    let rail = self.ui.widget(cx, ids!(window_strip));
                    self.ui.window(cx, ids!(main_window)).set_drag_region(cx, Some((rail, clients)));
                }
            }
            if let Event::Actions(actions) = event {
                let window = self.ui.window(cx, ids!(main_window));
                if self.ui.desktop_button(cx, ids!(window_min)).clicked(actions) {
                    window.minimize(cx);
                    return;
                }
                if self.ui.desktop_button(cx, ids!(window_max)).clicked(actions) {
                    if window.is_maximized(cx) { window.restore(cx); } else { window.maximize(cx); }
                    return;
                }
                if self.ui.desktop_button(cx, ids!(window_close)).clicked(actions) {
                    window.close(cx);
                    return;
                }
            }
        }
        #[cfg(target_os = "android")]
        if matches!(event, Event::Draw(_)) {
            let widget = self.ui.widget(cx, ids!(gallery));
            let background = widget.borrow_mut::<Gallery>().map(|gallery| {
                let colors = gallery.palette();
                let locked = gallery.android_lock_view.is_some();
                let fullscreen = !gallery.welcome_open()
                    && !gallery.settings.open
                    && !gallery.following.open
                    && !gallery.accounts.open
                    && if gallery.explore.open {
                        gallery
                            .explore
                            .detail
                            .as_ref()
                            .is_some_and(|d| d.fullscreen)
                    } else {
                        gallery.detail.as_ref().is_some_and(|d| d.fullscreen)
                    };
                if locked {
                    colors.background
                } else if fullscreen {
                    0x000000ff
                } else {
                    colors.page
                }
            });
            if let Some(background) =
                background.filter(|color| self.window_background != Some(*color))
            {
                let color = Vec4f::from_u32(background);
                let mut window = self.ui.widget(cx, ids!(main_window));
                script_apply_eval!(cx, window, { pass +: { clear_color: #(color) } });
                self.window_background = Some(background);
            }
        }
        if matches!(
            event,
            Event::Startup | Event::Signal | Event::Resume | Event::WindowGeomChange(_)
        ) {
            #[cfg(target_os = "linux")]
            system_appearance::sync_reduced_motion(cx);
            #[cfg(target_os = "linux")]
            if let Some(id) = self.ui.window(cx, ids!(main_window)).window_id() {
                let window = &cx.windows[id];
                let scale = system_appearance::scale();
                let dpi = window.native_dpi_factor() * scale;
                if window.is_created && (window.effective_dpi_factor() - dpi).abs() > f64::EPSILON {
                    cx.set_window_dpi_override(id, (scale != 1.).then_some(dpi));
                }
            }
            let widget = self.ui.widget(cx, ids!(gallery));
            if let Some(mut gallery) = widget.borrow_mut::<Gallery>() {
                let dark = crate::appearance::system_dark(cx);
                if std::mem::replace(&mut gallery.system_dark, dark) != dark
                    && gallery.welcome.appearance.mode == crate::appearance::Mode::System
                {
                    if self.input_rect.is_some() {
                        style_field(cx, self.ui.text_input(cx, ids!(tags)), gallery.palette());
                    }
                    cx.redraw_all();
                }
            };
        }
        #[cfg(target_os = "android")]
        if self.android_lock_event(cx, event) {
            // Hidden Makepad views still receive keyboard and clipboard events.
            if matches!(
                event,
                Event::KeyDown(_)
                    | Event::KeyUp(_)
                    | Event::TextInput(_)
                    | Event::TextCopy(_)
                    | Event::TextCut(_)
                    | Event::ImeAction(_)
                    | Event::A11yAction(_)
            ) {
                self.ui
                    .widget(cx, ids!(gallery))
                    .handle_event(cx, event, &mut Scope::empty());
            } else {
                self.ui.handle_event(cx, event, &mut Scope::empty());
            }
            if matches!(event, Event::Resume) && self.playing.is_some() {
                reconcile_video_playback(cx, &self.ui.video_player(cx, ids!(player)), true);
            }
            return;
        }
        let widget = self.ui.widget(cx, ids!(gallery));
        if let Some(mut gallery) = widget.borrow_mut::<Gallery>() {
            if gallery.update_dialog_input(cx, event) {
                return;
            }
            if !gallery.welcome_open() && gallery.notice_key(cx, event) {
                self.notice_events(cx, event, &mut gallery);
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
                if gallery.setup_hint_keys(cx, event) || gallery.offline_prompt_keys(cx, e) {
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
                } else if gallery.explore.open {
                    handled = gallery.explore_grid_key(cx, e);
                } else if !gallery.accounts.open
                    && !gallery.following.open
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
        {
            let widget = self.ui.widget(cx, ids!(gallery));
            if let Some(mut gallery) = widget.borrow_mut::<Gallery>() {
                if !gallery.welcome_open() && self.notice_events(cx, event, &mut gallery) {
                    return;
                }
            };
        }
        if !handled && !self.video_overlay_event(cx, event) {
            self.ui.handle_event(cx, event, &mut Scope::empty());
        }
        if matches!(event, Event::Resume) && self.playing.is_some() {
            reconcile_video_playback(cx, &self.ui.video_player(cx, ids!(player)), false);
        }
        let gallery = self.ui.widget(cx, ids!(gallery));
        let Some(mut gallery) = gallery.borrow_mut::<Gallery>() else {
            return;
        };
        #[cfg(target_os = "linux")]
        if let Event::WindowDragQuery(query) = event {
            use makepad_platform::event::WindowDragQueryResponse::{Caption, Client};
            if matches!(query.response.get(), Caption) && gallery.control_at(cx, query.abs) {
                query.response.set(Client);
            }
        }
        if gallery.welcome_open() {
            return;
        }
        if self.playing.is_some() {
            let player = self.ui.video_player(cx, ids!(player));
            let sound = VideoSound {
                volume: player.volume(),
                muted: player.is_muted(),
            };
            if sound != gallery.video_sound {
                gallery.video_sound = sound;
                gallery.request(cx, Request::SaveVideoSound(sound));
            }
        }
        if matches!(event, Event::Signal) {
            gallery.finish_post_link(cx, &self.ui.text_input(cx, ids!(tags)));
        }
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
        let bounds = layout.map(|layout| gallery.video_bounds.unwrap_or_else(|| gallery.media_frame(layout)));
        let bottom_inset = layout.map_or(0., |layout| {
            let bounds = gallery.media_frame(layout);
            (bounds.pos.y + bounds.size.y) - (layout.media.pos.y + layout.media.size.y)
        });
        let margin = layout.map_or(0., |layout| {
            video_overlay::transport_margin(layout, gallery.settings.fullscreen_actions)
        });
        if self.playback_margin != margin
            || self.playback_rect != bounds
            || self.playback_bottom_inset != bottom_inset
        {
            let bar = self.ui.widget(cx, ids!(player.controls.bottom_row.bar));
            if let Some(mut bar) = bar.borrow_mut::<GaussRoundedView>() {
                bar.walk.margin.right = margin;
                bar.walk.margin.bottom = bottom_inset;
                bar.redraw(cx);
            }
            if let Some(rect) = bounds {
                let (skip, elapsed) = video_overlay::transport_labels(rect.size.x, margin);
                bar.widget(cx, ids!(skip_button)).set_visible(cx, skip);
                bar.widget(cx, ids!(elapsed)).set_visible(cx, elapsed);
            }
            self.playback_margin = margin;
            self.playback_bottom_inset = bottom_inset;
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
                apply_video_sound(cx, &player, gallery.video_sound);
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
    site_info: Option<gooncave_core::files::FileSiteInfo>,
    info_height: f64,
    tags: Option<Result<tags::Panel, String>>,
    tags_height: f64,
    sections: library_sections::LibrarySections,
    related_pending: HashSet<usize>,
    source_text: info::SourceText,
    source_text_height: f64,
    source_comments: info::SourceComments,
    source_comments_offline: bool,
    source_comments_height: f64,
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
    #[rust]
    video_bounds: Option<Rect>,
    #[rust]
    library_video: library_video::LibraryVideo,
    #[rust]
    grid_motion: grid_motion::Motion,
    #[live]
    page_fade: DrawCachedQuad,
    #[rust]
    page_motion: page_motion::Motion,
    #[rust]
    library_stacks: crate::library_stacks::LibraryStacks,
    #[rust]
    library_stack_members: HashMap<usize, Vec<String>>,
    #[rust]
    library_duplicates_requested: bool,
    #[rust]
    library_duplicates_pending: bool,
    #[rust]
    video_sound: VideoSound,
    #[rust]
    library_navigation: library_navigation::LibraryNavigation,
    #[rust]
    post_link: search::PostLink,
    #[rust]
    offline: bool,
    #[rust(true)]
    system_dark: bool,
    #[rust]
    offline_query_dirty: bool,
    #[rust]
    offline_action: Option<Rect>,
    #[rust]
    offline_action_focused: bool,
    #[rust]
    offline_badge: Option<Rect>,
    #[rust]
    page_count: Option<(Rect, String)>,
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
    offline_icon: DrawSvg,
    #[live]
    lock_icon: DrawSvg,
    #[live]
    lock_key_icon: DrawSvg,
    #[live]
    lock_biometric_icon: DrawSvg,
    #[live]
    lock_delete_icon: DrawSvg,
    #[live]
    lock_heading: DrawText,
    #[live]
    lock_digit: DrawText,
    #[cfg(target_os = "android")]
    #[rust]
    android_lock_options: Option<app_lock::Options>,
    #[cfg(target_os = "android")]
    #[rust]
    android_lock_view: Option<app_lock::LockView>,
    #[cfg(target_os = "android")]
    #[rust]
    android_lock_targets: Vec<(Rect, app_lock::Input)>,
    #[cfg(target_os = "android")]
    #[rust]
    android_lock_pin_bounds: Option<Rect>,
    #[cfg(target_os = "android")]
    #[rust]
    android_lock_focus: Option<app_lock::Input>,
    #[rust]
    setup_hints: setup_hint::State,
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
    tile_card: DrawColor,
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
    #[live]
    nav_shade: DrawColor,
    #[live]
    nav_glyph: DrawText,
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
    #[cfg(any(target_os = "android", test))]
    #[rust]
    vertical_safe_insets: Vec2d,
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
    clipboard_read: Option<u64>,
    #[rust]
    notice_timer: Option<Timer>,
    #[rust]
    notice_interaction: imports::NoticeInteraction,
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
    pending: HashSet<String>,
    #[rust]
    images: HashMap<String, Option<Texture>>,
    #[rust]
    nav_arrows: nav_arrows::NavArrows,
}

impl Gallery {
    /// Expand the safe window frame into the Android status and navigation areas for drawing.
    pub(super) fn edge_frame(&self, frame: Rect) -> Rect {
        #[cfg(any(target_os = "android", test))]
        let frame = Rect {
            pos: frame.pos - dvec2(0., self.vertical_safe_insets.x),
            size: frame.size
                + dvec2(
                    0.,
                    self.vertical_safe_insets.x + self.vertical_safe_insets.y,
                ),
        };
        frame
    }

    pub(super) fn media_frame(&self, layout: MediaLayout) -> Rect {
        if layout.back.is_none() {
            self.edge_frame(layout.media)
        } else {
            layout.media
        }
    }

    fn search(&mut self, cx: &mut Cx, query: Query) {
        self.reload(cx, query, PageMode::Append);
    }

    fn reload(&mut self, cx: &mut Cx, query: Query, mode: PageMode) {
        self.clear_library_video(cx);
        if self.library_duplicates_pending || self.query == query || mode == PageMode::Imported {
            self.library_duplicates_requested = false;
            self.library_duplicates_pending = false;
        }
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
            self.request(
                cx,
                Request::Page(self.revision, query.clone(), 0, self.offline),
            );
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
            self.request(
                cx,
                Request::ReleaseOriginal(OriginalTarget::Viewer(detail.generation), detail.file_id),
            );
        }
        self.restore_library_navigation();
        self.restore_local_history(cx, return_to_history);
    }
    fn open(&mut self, cx: &mut Cx, index: usize) {
        self.completion.dismiss(cx, true);
        if self.page_mode != PageMode::Imported
            && index < self.files.len()
            && !self.viewer_file_hidden(index)
        {
            self.prepare_library_hero(index);
            self.close(cx);
            self.generation = self.generation.wrapping_add(1);
            self.detail = Some(Detail {
                file_id: self.files[index].id.clone(),
                generation: self.generation,
                info: if self.welcome.appearance.shows(Section::Info) {
                    info::rows(&self.files[index], None, self.stars_enabled)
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
            if self.welcome.appearance.shows(Section::Info) {
                let read = LibraryRead::SiteInfo(self.files[index].id.clone());
                self.request(cx, Request::LibraryRead(self.generation, read));
            }
            self.request_library_sections(cx);
            if self.welcome.appearance.shows(Section::Description) {
                self.request_source_text(cx);
            }
        }
    }

    fn activate_library_tile(&mut self, cx: &mut Cx, index: usize, select: bool) {
        if let Some(file) = self
            .files
            .get(index)
            .filter(|_| !self.viewer_file_hidden(index))
        {
            if select || !self.selection.ids.is_empty() {
                self.selection.toggle(file.id.clone());
            } else {
                self.open(cx, index);
            }
        }
    }

    fn clear_library_video(&mut self, cx: &mut Cx) {
        for (id, token) in self.library_video.clear(cx) {
            self.request(
                cx,
                Request::ReleaseOriginal(OriginalTarget::Tile(token), id),
            );
        }
    }

    fn inline_video_input(&self) -> bool {
        self.main_page()
            && !self.settings.open
            && !self.chrome.drawer
            && !self.chrome.showing_search()
            && self.selection.ids.is_empty()
    }

    fn tap_inline_video(&mut self, cx: &mut Cx, start: DVec2, end: DVec2) -> bool {
        if !self.inline_video_input() || self.chrome.covers_header(end) {
            return false;
        }
        match self.library_video.tap(cx, start, end) {
            library_video::VideoTap::Miss => false,
            library_video::VideoTap::Handled => true,
            library_video::VideoTap::Resolve { id, token } => {
                self.request(
                    cx,
                    Request::ResolveOriginal(OriginalTarget::Tile(token), id, self.offline),
                );
                true
            }
        }
    }

    fn visible_grid_tiles(&self) -> impl Iterator<Item = &Tile> {
        self.grid_tiles_in(self.viewport)
    }

    fn grid_tiles_in(&self, rect: Rect) -> impl Iterator<Item = &Tile> {
        let start = self.grid_scroll + rect.pos.y - self.viewport.pos.y;
        self.grid
            .iter()
            .flat_map(move |grid| grid.visible(start, start + rect.size.y))
            .filter(|tile| !self.viewer_file_hidden(tile.index))
    }

    fn grid_tile_bounds(&self, tile: &Tile) -> Rect {
        Rect {
            pos: self.viewport.pos + dvec2(tile.x, tile.y - self.grid_scroll),
            size: dvec2(tile.width, tile.height),
        }
    }

    fn request_library_sections(&mut self, cx: &Cx) {
        let Some(detail) = &mut self.detail else {
            return;
        };
        let generation = detail.generation;
        let id = detail.file_id.clone();
        let show_pools =
            self.welcome.appearance.shows(Section::Pools) && detail.sections.pools.items.is_empty();
        let show_related = self.welcome.appearance.shows(Section::Related)
            && detail.sections.related.posts.is_empty();
        detail.sections.related.pending = show_related
            && detail.sections.related.posts.is_empty()
            && self
                .files
                .get(detail.index)
                .is_some_and(|file| file.has_relations);
        if show_pools {
            self.request(
                cx,
                Request::LibraryRead(generation, LibraryRead::Pools(id.clone(), self.offline)),
            );
        }
        if show_related {
            self.request(
                cx,
                Request::LibraryRead(generation, LibraryRead::Related(id, self.offline)),
            );
        }
    }

    fn load_library_related_thumbnails(&mut self, cx: &Cx) {
        let Some(detail) = &mut self.detail else {
            return;
        };
        let generation = detail.generation;
        let related = &detail.sections.related;
        let jobs = related
            .visible_indices()
            .filter(|index| {
                !related.images.contains_key(index) && !detail.related_pending.contains(index)
            })
            .take(worker::EXPLORE_THUMB_LIMIT.saturating_sub(detail.related_pending.len()))
            .map(|index| {
                let post = &related.posts[index].post;
                (
                    index,
                    post.preview_url
                        .as_ref()
                        .or(post.sample_url.as_ref())
                        .cloned(),
                )
            })
            .collect::<Vec<_>>();
        for (index, path) in jobs {
            if let Some(path) = path {
                self.detail.as_mut().unwrap().related_pending.insert(index);
                self.request(
                    cx,
                    Request::LibraryRead(generation, LibraryRead::Thumbnail(index, path)),
                );
            } else {
                self.detail
                    .as_mut()
                    .unwrap()
                    .sections
                    .related
                    .images
                    .insert(index, None);
            }
        }
    }

    fn request_source_text(&mut self, cx: &Cx) {
        let Some(detail) = &mut self.detail else {
            return;
        };
        detail.source_text.retrying = true;
        let request = Request::LibraryRead(
            detail.generation,
            LibraryRead::SourceText(detail.file_id.clone(), self.offline),
        );
        self.request(cx, request);
    }

    fn request_library_comments(&mut self, cx: &Cx) {
        let Some(detail) = &mut self.detail else {
            return;
        };
        detail.source_comments.retrying = true;
        let request = Request::LibraryRead(
            detail.generation,
            LibraryRead::Comments(detail.file_id.clone(), self.offline),
        );
        self.request(cx, request);
    }

    fn step(&mut self, cx: &mut Cx, direction: isize) {
        if let Some(detail) = &self.detail {
            if let Some(index) = self.viewer_step_index(detail.index, direction) {
                if direction != 0 {
                    let fullscreen = detail.fullscreen;
                    self.open_library_list_file(cx, index);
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
        let media = layout.map_or(frame, |layout| self.media_frame(layout));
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
                let seeking = self.inline_video_input()
                    && !self.chrome.covers_header(e.abs)
                    && self.library_video.seek(cx, e.abs, e.abs);
                if self.chrome.filters
                    && self.chrome.has_text
                    && self.chrome.panel(frame).clear().contains(e.abs)
                {
                    cx.fingers.mark_press_as_keeping_key_focus(e.digit_id);
                } else {
                    cx.set_key_focus(self.area);
                }
                if self.points.is_empty() {
                    if !seeking
                        && e.device.is_touch()
                        && self.main_page()
                        && self.selection.ids.is_empty()
                    {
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
                if !seeking {
                    self.start_press(cx, e.abs);
                }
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
                if self.inline_video_input() && self.library_video.seek(cx, e.abs_start, e.abs) {
                    self.selection.cancel(cx);
                    self.area.redraw(cx);
                    return;
                }
                if let Some(detail) = &mut self.detail {
                    let delta = e.abs - e.abs_start;
                    if !self.pinching
                        && !detail.fullscreen
                        && delta.x.abs() > delta.y.abs()
                        && detail.sections.contains_related(e.abs_start)
                    {
                        detail.sections.scroll(e.abs_start, old.x - e.abs.x);
                        self.area.redraw(cx);
                        return;
                    }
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
                let sides = self.library_sides();
                if let Some(detail) = &mut self.detail {
                    let layout = layout.unwrap();
                    if let Some(action) = (tap && !detail.fullscreen)
                        .then(|| detail.sections.tap(e.abs_start, e.abs))
                        .flatten()
                    {
                        self.library_section_action(cx, action);
                    } else if tap
                        && detail
                            .retry_original
                            .is_some_and(|r| r.contains(e.abs) && r.contains(e.abs_start))
                    {
                        detail.retry_failed_original();
                    } else if tap
                        && !detail.fullscreen
                        && self.welcome.appearance.shows(Section::Description)
                        && detail.source_text.hit_at(e.abs_start)
                        && detail.source_text.hit_at(e.abs)
                    {
                        if detail.source_text.tap(cx, e.abs) {
                            self.request_source_text(cx);
                        }
                    } else if tap
                        && !detail.fullscreen
                        && self.welcome.appearance.shows(Section::Comments)
                        && detail.source_comments.hit_at(e.abs_start)
                        && detail.source_comments.hit_at(e.abs)
                    {
                        if detail.source_comments.tap(cx, e.abs) {
                            self.request_library_comments(cx);
                        }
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
                    } else if let Some(direction) = (tap
                        && !e.device.is_touch()
                        && layout.back.is_some())
                    .then(|| nav_arrows::at(media, e.abs, sides))
                    .flatten()
                    {
                        self.step(cx, direction);
                    } else if tap && e.tap_count == 2 && media.contains(e.abs) {
                        detail.zoom = detail.zoom.double_tap(
                            &mut detail.fullscreen,
                            self.settings.double_tap,
                            e.abs - center,
                            media.size,
                        );
                    } else if !tap
                        && detail.zoom.scale == 1.
                        && (detail.fullscreen || !detail.sections.contains_related(e.abs_start))
                    {
                        self.step(cx, swipe(delta, e.time - e.capture_time, frame.size.x));
                    }
                } else if tap
                    && !self.selection.consumed
                    && self.trash.open
                    && self.tap_trash(cx, e.abs)
                {
                    // The trash page's own controls handled the tap.
                } else if tap && !self.selection.consumed && self.chrome_tap(cx, frame, e.abs) {
                    self.pointer_opened(was_drawer, was_filters);
                    if !self.chrome.filters {
                        self.completion.dismiss(cx, true);
                    }
                } else if tap
                    && !self.selection.consumed
                    && self.viewport.contains(e.abs)
                    && (self.trash.open
                        || !self.tap_library_star(cx, e.abs)
                            && !self.tap_inline_video(cx, e.abs_start, e.abs))
                {
                    if let Some(index) = self.tile_at(e.abs).filter(|_| !self.trash.open) {
                        self.activate_library_tile(
                            cx,
                            index,
                            e.modifiers.control || e.modifiers.logo || e.modifiers.shift,
                        );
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
#[cfg(target_os = "linux")]
impl Gallery {
    /// Whether a control lies at `point`, so that the strip that moves the window leaves it its
    /// clicks. A tile scrolled under the strip is taller than any control and does not count.
    fn control_at(&self, cx: &Cx, point: Vec2d) -> bool {
        use makepad_platform::a11y_tree::Actions;
        const TALLEST_CONTROL: f32 = 48.;
        let mut parts = Vec::new();
        self.semantics_parts(cx, &mut parts);
        let (x, y) = (point.x as f32, point.y as f32);
        parts.iter().any(|(_, _, node)| {
            let bounds = &node.bounds;
            node.actions.contains(Actions::PRESS)
                && bounds.h <= TALLEST_CONTROL
                && (bounds.x..bounds.x + bounds.w).contains(&x)
                && (bounds.y..bounds.y + bounds.h).contains(&y)
        })
    }
}

const OFFLINE_LIBRARY_ACTION: u64 = live_id!(offline_library_action).0;
const OFFLINE_STATUS: u64 = live_id!(offline_status).0;

impl Widget for Gallery {
    #[cfg(target_os = "android")]
    fn semantics(&self, _cx: &Cx, node: &mut makepad_platform::a11y_tree::Node) {
        self.android_lock_semantics(node);
    }

    fn semantics_parts(
        &self,
        cx: &Cx,
        out: &mut Vec<(u64, Option<u64>, makepad_platform::a11y_tree::Node)>,
    ) {
        #[cfg(target_os = "android")]
        if self.android_lock_view.is_some() {
            self.android_lock_semantics_parts(out);
            return;
        }
        self.setup_hint_semantics(out);
        self.settings_root_semantics(out);
        self.accounts_semantics(out);
        self.appearance_semantics(out);
        self.explore_grid_semantics(out);
        self.explore_detail_menu_semantics(cx, out);
        self.explore_pool_semantics(cx, out);
        self.library_empty_semantics(out);
        self.library_more_semantics(out);
        self.trash_semantics(out);
        self.library_tile_semantics(out);
        self.selection_bar_semantics(out);
        self.library_viewer_semantics(cx, out);
        use makepad_platform::{
            a11y,
            a11y_tree::{Actions, Node, Role, States},
        };
        if let Some(bounds) = self.offline_badge {
            out.push((
                OFFLINE_STATUS,
                None,
                Node {
                    role: Role::StaticText,
                    name: "Offline".into(),
                    bounds: a11y::semantic_rect(bounds),
                    ..Default::default()
                },
            ));
        }
        if let Some((bounds, label)) = self.page_count.as_ref().filter(|_| !self.chrome.drawer) {
            out.push((
                live_id!(page_heading_count).0,
                None,
                Node {
                    role: Role::StaticText,
                    name: label.clone(),
                    bounds: a11y::semantic_rect(*bounds),
                    ..Default::default()
                },
            ));
        }
        if let Some(bounds) = self.offline_action.filter(|_| !self.chrome.drawer) {
            out.push((
                OFFLINE_LIBRARY_ACTION,
                None,
                Node {
                    role: Role::Button,
                    name: "Show downloaded files".into(),
                    bounds: a11y::semantic_rect(bounds),
                    states: States::FOCUSABLE,
                    actions: Actions::PRESS,
                    ..Default::default()
                },
            ));
        }
        self.notice_semantics(out);
    }

    fn handle_action(
        &mut self,
        cx: &mut Cx,
        request: &makepad_platform::a11y_tree::ActionRequest,
        _scope: &mut Scope,
    ) -> makepad_platform::a11y_tree::ActionResult {
        #[cfg(target_os = "android")]
        if self.android_lock_view.is_some() {
            return self.android_lock_accessibility_action(cx, request);
        }
        use makepad_platform::a11y_tree::{ActionResult, Actions};
        if self.notice_accessibility_action(cx, request) {
            return ActionResult::Handled;
        }
        if self.offline_action.is_some()
            && !self.chrome.drawer
            && request.action == Actions::PRESS
            && cx.a11y.action_part_key(request.node) == Some(OFFLINE_LIBRARY_ACTION)
        {
            self.close_explore(cx);
            return ActionResult::Handled;
        }
        for dispatch in [
            Self::settings_root_action,
            Self::accounts_action,
            Self::appearance_action,
            Self::explore_detail_menu_action,
            Self::explore_pool_action,
            Self::explore_grid_action,
            Self::library_empty_action,
            Self::library_more_action,
            Self::trash_action,
            Self::library_tile_action,
            Self::selection_bar_action,
            Self::library_viewer_action,
        ] {
            let result = dispatch(self, cx, request);
            if !matches!(result, ActionResult::Unhandled) {
                return result;
            }
        }
        self.setup_hint_action(cx, request)
    }

    fn handle_event(&mut self, cx: &mut Cx, event: &Event, _scope: &mut Scope) {
        if self.page_motion.frame.is_event(event).is_some() {
            self.page_motion.on_frame();
            self.area.redraw(cx);
        }
        // A slow site was listed or taken off the list.
        if matches!(event, Event::Signal) && self.explore.open && self.explore.loading {
            self.area.redraw(cx);
        }
        if self.nav_arrows.frame.is_event(event).is_some()
            || (self.nav_arrows.follow(event)
                && (self.detail.is_some() || self.explore.detail.is_some()))
        {
            self.area.redraw(cx);
        }
        #[cfg(target_os = "android")]
        if self.android_lock_view.is_some()
            && !matches!(event, Event::Signal | Event::Pause | Event::Resume)
        {
            self.android_lock_input(cx, event);
            return;
        }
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

        if matches!(event, Event::Startup | Event::Signal | Event::Resume) {
            let offline = !network::online();
            if offline != self.offline {
                self.offline = offline;
                if self.ready {
                    use makepad_platform::a11y_tree::Live;
                    cx.a11y_announce(if offline { "Offline" } else { "Connected" }, Live::Polite);
                }
                self.offline_query_dirty |= self.ready && !self.query.downloaded;
                if !offline {
                    self.explore_reconnected(cx);
                    if let Some(detail) = &mut self.detail {
                        if detail.original_error.as_deref() == Some(worker::OFFLINE_ORIGINAL) {
                            detail.retry_failed_original();
                        }
                        detail
                            .sections
                            .related
                            .images
                            .retain(|_, image| image.is_some());
                    }
                    self.request_library_sections(cx);
                    if self.welcome.appearance.shows(Section::Description)
                        && self
                            .detail
                            .as_ref()
                            .is_some_and(|detail| !detail.source_text.retrying)
                    {
                        self.request_source_text(cx);
                    }
                }
                self.area.redraw(cx);
            }
        }
        if self.offline_action_focused
            && matches!(event, Event::MouseDown(_) | Event::TouchUpdate(_))
        {
            self.offline_action_focused = false;
            self.area.redraw(cx);
        }
        self.update_tick(cx, event);
        self.setup_hint_tick(cx, event);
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
        self.grid_motion_event(cx, event);
        if matches!(event, Event::QuitRequested(_) | Event::Shutdown) {
            self.clear_library_video(cx);
            self.clear_explore_inline_video(cx);
        } else if self.library_video.handle_event(cx, event) {
            self.area.redraw(cx);
        }
        self.explore_inline_video_event(cx, event);
        let video_failures = self.library_video.take_failures();
        if !video_failures.is_empty() {
            for (file, token) in video_failures {
                self.request(
                    cx,
                    Request::ReleaseOriginal(OriginalTarget::Tile(token), file),
                );
            }
            self.notices.push_back(imports::Notice::Error(
                "Could not play this video. Tap Play to try again.".into(),
            ));
            self.area.redraw(cx);
        }
        self.library_star_clock_event(cx, event);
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
            let frame = self.area.rect(cx);
            let edge = self.edge_frame(frame);
            if let Some(detail) = &mut self.detail {
                let media = if detail.fullscreen {
                    edge
                } else {
                    detail.layout(frame, &self.files[detail.index]).media
                };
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
                            Reply::AccountSites(sites) => self.account_sites_loaded(cx, sites),
                            Reply::LibraryDuplicateGroups(_, result) => {
                                self.library_duplicates_pending = false;
                                match result {
                                    Ok(groups) => {
                                        self.library_stacks.replace(groups);
                                        self.grid = None;
                                    }
                                    Err(error) => {
                                        eprintln!("[developer] Could not load Library duplicates: {error}");
                                        self.notices.push_back(imports::Notice::Error(format!(
                                            "Duplicate stacks unavailable: {error}"
                                        )));
                                    }
                                }
                            }
                            Reply::Appearance(result) => self.welcome.appearance_reply(result),
                            Reply::VideoSound(sound) => self.video_sound = sound,
                            Reply::SetupHints(saved) => self.setup_hints_loaded(cx, saved),
                            Reply::SetupSources(result) => self.setup_sources_read(cx, result),
                            Reply::SetupAccountTip(token, tip, result) => {
                                self.setup_account_tip_reply(cx, token, tip, result);
                            }
                            Reply::Saved(result) if self.welcome.pending.is_some() => {
                                self.welcome_saved(cx, result)
                            }
                            Reply::Saved(result) => self.settings.saved.push(result),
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
                            Reply::Edited(bulk::BatchResult {
                                notice,
                                votes,
                                deleted,
                            }) => {
                                if !votes.is_empty() {
                                    for file in self
                                        .files
                                        .iter_mut()
                                        .chain(
                                            self.explore.local_history.library.iter_mut().flatten(),
                                        )
                                        .chain(self.library_navigation.library.iter_mut().flatten())
                                    {
                                        if let Some(values) = votes.get(&file.id) {
                                            values.apply(file);
                                        }
                                    }
                                    self.update_viewer_info(cx);
                                }
                                self.bulk.running = false;
                                self.notices.push_back(notice);
                                if !deleted.is_empty() {
                                    if self.trash.open {
                                        self.trash.refresh = true;
                                    } else {
                                        self.remove_library_files(cx, |hash| {
                                            deleted.contains(hash)
                                        });
                                    }
                                } else if !self.query.tags.is_empty()
                                    || self.query.order == Order::Stars
                                {
                                    self.refresh = true;
                                }
                            }
                            #[cfg(any(target_os = "ios", target_os = "android"))]
                            Reply::SharedImported(result) => match result {
                                Ok((changed, messages)) => {
                                    imported |= changed;
                                    if changed {
                                        self.note_setup_import(cx);
                                    }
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
                                        if changed {
                                            self.note_setup_import(cx);
                                        }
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
                            Reply::SearchPostLink(revision, result) => {
                                self.receive_post_link(revision, result);
                            }
                            reply @ (Reply::SubscriptionCount(..)
                            | Reply::SubscriptionProgress(..)
                            | Reply::ExploreSites(..)
                            | Reply::ExplorePage(..)
                            | Reply::ExploreTotals(..)
                            | Reply::ExploreGalleryFavorites(..)
                            | Reply::Pool(..)
                            | Reply::ExploreRelations(..)
                            | Reply::RelatedThumb(..)
                            | Reply::ExploreTags(..)
                            | Reply::ExploreText(..)
                            | Reply::ExploreComments(..)
                            | Reply::ExploreDetailMedia(..)
                            | Reply::ExploreTileVideo(..)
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
                                self.trash.enabled = Some(prefs.trash_enabled);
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
                                self.setup_hints.explore_blacklist =
                                    Some(prefs.blacklist.apply_to_explore);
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
                                    // Start a new generation for the imported page.
                                    self.revision = self.revision.wrapping_add(1);
                                    self.pending.clear();
                                    if self.library_duplicates_pending {
                                        self.library_duplicates_requested = false;
                                        self.library_duplicates_pending = false;
                                    }
                                    self.images.retain(|_, image| image.is_some());
                                    self.scroll = 0.;
                                }
                                let library = self
                                    .explore
                                    .local_history
                                    .library
                                    .as_mut()
                                    .or(self.library_navigation.library.as_mut())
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
                            Reply::LibrarySiteInfo(generation, result) => {
                                if let Some(detail) = self
                                    .detail
                                    .as_mut()
                                    .filter(|detail| detail.generation == generation)
                                {
                                    match result {
                                        Ok(info) => {
                                            detail.site_info = info;
                                            self.update_viewer_info(cx);
                                        }
                                        Err(error) => gooncave_core::eprintln!(
                                            "[developer] Could not load the saved site info: {error}"
                                        ),
                                    }
                                }
                            }
                            Reply::LibraryPools(generation, result) => {
                                if let Some(detail) = self
                                    .detail
                                    .as_mut()
                                    .filter(|detail| detail.generation == generation)
                                {
                                    match result {
                                        Ok(pools) => detail.sections.pools.items = pools,
                                        Err(error) => gooncave_core::eprintln!(
                                            "[developer] Could not load Library pools: {error}"
                                        ),
                                    }
                                }
                            }
                            Reply::LibraryRelated(generation, result) => {
                                if let Some(detail) = self
                                    .detail
                                    .as_mut()
                                    .filter(|detail| detail.generation == generation)
                                {
                                    detail.sections.related.pending = false;
                                    match result {
                                        Ok(posts) => detail.sections.related.posts = posts,
                                        Err(error) => gooncave_core::eprintln!(
                                            "[developer] Could not load Library related posts: {error}"
                                        ),
                                    }
                                }
                            }
                            Reply::LibraryRelatedThumb(generation, index, result) => {
                                if let Some(detail) = self
                                    .detail
                                    .as_mut()
                                    .filter(|detail| detail.generation == generation)
                                {
                                    detail.related_pending.remove(&index);
                                    let texture = match result {
                                        Ok(image) => Some(image.into_new_texture(cx)),
                                        Err(error) => {
                                            gooncave_core::eprintln!(
                                                "[developer] Could not load a related thumbnail: {error}"
                                            );
                                            None
                                        }
                                    };
                                    detail.sections.related.images.insert(index, texture);
                                }
                            }
                            Reply::LibraryPost(generation, result) => {
                                if let Some(detail) = self
                                    .detail
                                    .as_mut()
                                    .filter(|detail| detail.generation == generation)
                                {
                                    detail.sections.pools.busy = false;
                                    match result {
                                        Ok(post) => self.open_library_neighbor(cx, *post, None),
                                        Err(error) => {
                                            self.notices.push_back(imports::Notice::Error(error))
                                        }
                                    }
                                }
                            }
                            Reply::LibraryAsideFile(generation, token, result) => {
                                self.library_aside_reply(cx, generation, token, result);
                            }
                            Reply::SourceText(generation, offline, result) => {
                                if let Some(detail) = self
                                    .detail
                                    .as_mut()
                                    .filter(|detail| detail.generation == generation)
                                {
                                    detail.source_text.retrying = false;
                                    detail.source_text.result = Some(result);
                                    if offline && !self.offline {
                                        self.request_source_text(cx);
                                    }
                                }
                            }
                            Reply::LibraryComments(generation, offline, result) => {
                                if let Some(detail) = self
                                    .detail
                                    .as_mut()
                                    .filter(|detail| detail.generation == generation)
                                {
                                    detail.source_comments.retrying = false;
                                    detail.source_comments.result = Some(result);
                                    detail.source_comments_offline = offline;
                                }
                            }
                            Reply::OriginalPath(OriginalTarget::Tile(token), id, result) => {
                                let error = result.as_ref().err().cloned();
                                let handled = self.library_video.reply(cx, &id, token, result);
                                if !handled || error.is_some() {
                                    self.request(
                                        cx,
                                        Request::ReleaseOriginal(OriginalTarget::Tile(token), id),
                                    );
                                }
                                if let Some(error) = error.filter(|_| handled) {
                                    self.notices.push_back(imports::Notice::Error(error));
                                }
                            }
                            Reply::OriginalPath(OriginalTarget::Viewer(generation), _, result) => {
                                if let Some(detail) =
                                    self.detail.as_mut().filter(|d| d.generation == generation)
                                {
                                    match result {
                                        Ok(path) => {
                                            self.request(cx, Request::Original(generation, path))
                                        }
                                        Err(error) => {
                                            if self.offline || error != worker::OFFLINE_ORIGINAL {
                                                detail.failed = true;
                                                detail.original_error = Some(error);
                                            }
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
                            Reply::GridMotion(token, result) => {
                                self.grid_motion_reply(cx, token, result)
                            }
                            Reply::GridMotionFrame(token, result) => {
                                self.grid_motion_frame(cx, token, result)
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
                            Reply::Thumb(_, name, image) => {
                                self.pending.remove(&name);
                                let texture = match image {
                                    Ok(data) => Some(data.into_new_texture(cx)),
                                    Err(e) => {
                                        gooncave_core::eprintln!(
                                            "[developer] Thumbnail unavailable: {e}"
                                        );
                                        None
                                    }
                                };
                                self.images.insert(name, texture);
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
                let frame = self.area.rect(cx);
                let edge = self.edge_frame(frame);
                if let Some(detail) = &mut self.detail {
                    let horizontal = if e.modifiers.shift && e.scroll.x == 0. {
                        e.scroll.y
                    } else {
                        e.scroll.x
                    };
                    if !detail.fullscreen && detail.sections.scroll(e.abs, horizontal) {
                        e.handled_x.set(true);
                        if e.modifiers.shift {
                            e.handled_y.set(true);
                        }
                        self.area.redraw(cx);
                        return;
                    }
                    let rect = if detail.fullscreen {
                        edge
                    } else {
                        detail.layout(frame, &self.files[detail.index]).media
                    };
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
        cx.begin_turtle(
            walk,
            Layout {
                clip_y: !cfg!(target_os = "android"),
                ..Layout::default()
            },
        );
        let frame = cx.turtle().rect();
        #[cfg(target_os = "android")]
        {
            let insets = cx.display_context.safe_area_insets;
            self.vertical_safe_insets = dvec2(insets.top, insets.bottom);
        }
        self.setup_hints.clear_frame();
        self.video_bounds = None;
        self.clear_library_star_frame();
        self.offline_action = None;
        self.offline_badge = None;
        self.page_count = None;
        self.chrome.notice = None;
        #[cfg(target_os = "android")]
        if let Some(view) = self.android_lock_view.clone() {
            self.finish_grid_motion(cx, false);
            self.clear_library_video(cx);
            self.clear_explore_inline_video(cx);
            self.schedule_library_star_clock(cx);
            self.draw_android_lock(cx, frame, &view);
            cx.end_turtle_with_area(&mut self.area);
            return DrawStep::done();
        }
        let library_visible_or_under_detail =
            self.main_page() || (self.detail.is_some() && !self.explore.open && !self.trash.open);
        if !self.main_page() || self.settings.open || self.chrome.settings {
            self.library_duplicates_requested = false;
        }
        if library_visible_or_under_detail && !self.settings.open {
            self.library_video.begin_frame();
        } else {
            self.clear_library_video(cx);
        }
        self.begin_explore_inline_video_frame();
        let motion_enabled = !tween::tween_ticker_ref(cx).reduced_motion;
        let page = self.motion_page();
        let (transform, leaving_transform, leaving_in_front) =
            self.page_motion.advance(cx, page, frame, motion_enabled);
        let moving = self.page_motion.moving();
        if moving {
            self.surface.color = Vec4f::from_u32(self.palette().page);
            self.surface.draw_abs(cx, frame);
        }
        let settings_clip = moving
            && matches!(page, page_motion::Page::Settings(_))
            && frame.size.x >= chrome::WIDE;
        if settings_clip {
            let sidebar = chrome::menu_width(frame.size.x);
            cx.push_clip_rect(chrome::rect(
                frame.pos + dvec2(sidebar, 0.),
                frame.size.x - sidebar,
                frame.size.y,
            ));
        }
        if moving && !leaving_in_front {
            self.page_motion.draw_leaving(cx, &leaving_transform);
        }
        let fade = if leaving_in_front {
            None
        } else {
            self.page_motion.begin_fade(cx)
        };
        if fade.is_some() {
            cx.begin_turtle(
                Walk {
                    abs_pos: Some(frame.pos),
                    width: Size::Fixed(frame.size.x),
                    height: Size::Fixed(frame.size.y),
                    ..Default::default()
                },
                Layout::flow_overlay(),
            );
        }
        let mut list = self.page_motion.list.take().unwrap_or_else(|| DrawList2d::new(cx));
        list.begin_always(cx);
        list.set_view_transform_self_only(cx, &transform);
        self.page_motion.recording = true;
        self.draw_page(cx, frame);
        self.page_motion.recording = false;
        list.end(cx);
        list.set_view_transform(cx, &transform);
        self.page_motion.list = Some(list);
        if let Some(fade) = fade {
            cx.end_turtle();
            self.page_motion.end_fade(cx, &mut self.page_fade, fade);
        }
        if moving && leaving_in_front {
            let fade = self.page_motion.begin_fade(cx);
            self.page_motion.draw_leaving(cx, &leaving_transform);
            if let Some(fade) = fade {
                self.page_motion.end_fade(cx, &mut self.page_fade, fade);
            }
        }
        if settings_clip {
            cx.pop_clip_rect();
        }
        self.draw_motion_shell(cx, frame);
        self.draw_page_hero(cx, frame);
        self.finish_grid_motion(cx, motion_enabled);
        self.finish_explore_inline_video_frame(cx);
        if !self.chrome.drawer {
            self.library_video.finish_frame(cx);
        }
        self.schedule_library_star_clock(cx);
        if self.offline_action.is_none() {
            self.offline_action_focused = false;
        }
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
        if self.offline_query_dirty && self.detail.is_none() && !self.trash.open {
            self.offline_query_dirty = false;
            self.search(cx, self.query.clone());
        }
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
        let edge = self.edge_frame(frame);
        if let Some(detail) = &mut self.detail {
            let video = detail.video.is_some();
            let layout = detail.layout(frame, &self.files[detail.index]);
            let picture_frame = if detail.fullscreen {
                edge
            } else {
                layout.media
            };
            layout.draw_background(
                cx,
                edge,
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
                let mut sections = std::mem::take(&mut detail.sections);
                pos.y = sections.draw(self, cx, pos.x, pos.y, layout.media.size.x);
                self.detail.as_mut().unwrap().sections = sections;
                self.load_library_related_thumbnails(cx);
                let mut source_text =
                    std::mem::take(&mut self.detail.as_mut().unwrap().source_text);
                let next_y = if self.welcome.appearance.shows(Section::Description) {
                    source_text.draw(self, cx, pos.x, pos.y, layout.media.size.x)
                } else {
                    pos.y
                };
                let detail = self.detail.as_mut().unwrap();
                detail.source_text = source_text;
                detail.source_text_height = next_y - pos.y;
                pos.y = next_y;
                detail.tags_height = if self.welcome.appearance.shows(Section::Tags) {
                    let form = detail.tag_form(layout.media);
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
                        form,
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
                pos.y += detail.tags_height;
                let show_comments = self.welcome.appearance.shows(Section::Comments);
                let request_comments = show_comments
                    && !detail.source_comments.retrying
                    && (detail.source_comments.result.is_none()
                        || (detail.source_comments_offline && !self.offline))
                    && explore::detail::comments_near_screen(pos.y, frame);
                if request_comments {
                    self.request_library_comments(cx);
                }
                let detail = self.detail.as_mut().unwrap();
                let mut comments = std::mem::take(&mut detail.source_comments);
                let end = if show_comments {
                    comments.draw(self, cx, pos.x, pos.y, layout.media.size.x, self.offline)
                } else {
                    pos.y
                };
                let detail = self.detail.as_mut().unwrap();
                detail.source_comments = comments;
                detail.source_comments_height = end - pos.y;
                pos.y = end;
                let info_start = pos.y;
                if !detail.info.is_empty() {
                    self.info_title
                        .draw_abs(cx, pos + dvec2(0., 4.), "FILE INFO");
                    pos.y += 37.4;
                    for (label, value) in &detail.info {
                        self.info_label.draw_abs(cx, pos, label);
                        let indent = tags::measure(cx, &mut self.info_label, label) + 4.;
                        let width = (layout.media.size.x - indent).max(1.);
                        let lines = chrome::notice_lines(value, width, |line| {
                            tags::measure(cx, &mut self.info_value, line)
                        });
                        for line in lines {
                            self.info_value.draw_abs(cx, pos + dvec2(indent, 0.), line);
                            pos.y += 20.;
                        }
                    }
                }
                detail.info_height = pos.y - info_start;
            }
            let detail = self.detail.as_mut().unwrap();
            if video {
                let (bounds, _) = detail.pull.picture(cx, picture_frame, detail.fullscreen, frame.size.y);
                self.video_bounds = Some(bounds);
                self.surface.color = Vec4f::from_u32(0x000000ff);
                self.surface.draw_abs(cx, bounds);
            } else if let Some((texture, size)) = &detail.image {
                self.picture.draw_vars.set_texture(0, texture);
                let fitted = detail.zoom.fit(picture_frame, *size);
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
                let clip = if moving { edge } else { picture_frame };
                cx.begin_turtle(
                    Walk {
                        abs_pos: Some(clip.pos),
                        width: Size::Fixed(clip.size.x),
                        height: Size::Fixed(clip.size.y),
                        ..Default::default()
                    },
                    Layout::default(),
                );
                if !self.page_motion.hero_active() {
                    self.picture.draw_abs(cx, picture);
                }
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
                    if let Some(texture) = self.page_motion.hero_texture() {
                        if !self.page_motion.hero_active() {
                            let file = &self.files[detail.index];
                            if let Some((width, height)) = file.width.zip(file.height) {
                                let fitted = detail.zoom.fit(picture_frame, dvec2(width as f64, height as f64));
                                self.picture.draw_vars.set_texture(0, texture);
                                self.picture.border_radius =
                                    if !detail.fullscreen && (fitted.size.x - layout.media.size.x).abs() < 0.5 { 8. } else { 0. };
                                cx.begin_turtle(
                                    Walk {
                                        abs_pos: Some(picture_frame.pos),
                                        width: Size::Fixed(picture_frame.size.x),
                                        height: Size::Fixed(picture_frame.size.y),
                                        ..Default::default()
                                    },
                                    Layout::default(),
                                );
                                self.picture.draw_abs(cx, fitted);
                                cx.end_turtle();
                            }
                        }
                    } else if !self.page_motion.hero_active() {
                        self.message.draw_abs(cx, pos, "Loading…");
                    }
                    if self.original_loading != Some(detail.generation) {
                        let id = detail.file_id.clone();
                        let generation = detail.generation;
                        self.original_loading = Some(generation);
                        self.request(
                            cx,
                            Request::ResolveOriginal(
                                OriginalTarget::Viewer(generation),
                                id,
                                self.offline,
                            ),
                        );
                    }
                }
            }
            let mut overlay = video.then(|| self.begin_video_overlay(cx));
            if layout.back.is_some() {
                let sides = self.library_sides();
                let id = self.detail.as_ref().map(|detail| detail.file_id.clone());
                self.draw_nav_arrows(cx, layout.media, sides, video, id.as_deref());
            }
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

        let rect = if !self.trash.open {
            self.layout_filters(cx, frame)
        } else {
            self.surface.color = Vec4f::from_u32(self.palette().page);
            self.surface.draw_abs(cx, frame);
            let top = frame.pos + dvec2(PADDING, PADDING);
            let width = frame.size.x - PADDING * 2.;
            let header = self.draw_trash_header(cx, top, width);
            Rect {
                pos: top + dvec2(0., header),
                size: dvec2(width, frame.size.y - PADDING * 2. - header),
            }
        };
        // Makepad's Sdf2d.box draws a radius twice the value passed to DrawImage.
        self.picture.border_radius = if self.trash.open { 6. } else { 8. };
        if self.grid_width != rect.size.x || self.grid.is_none() {
            if let Some(mut grid) = Grid::new(
                rect.size.x,
                GAP,
                if self.trash.open { 1 } else { self.max_columns },
            ) {
                self.library_stack_members.clear();
                if self.trash.open {
                    for _ in &self.files {
                        grid.append_height(trash::ROW);
                    }
                } else {
                    for stack in self.library_stacks.stacks(&self.files) {
                        let file = &self.files[stack.anchor];
                        grid.append_at(stack.anchor, file.width.zip(file.height));
                        if stack.members.len() > 1 {
                            self.library_stack_members
                                .insert(stack.anchor, stack.members);
                        }
                    }
                }
                self.grid = Some(grid);
                self.grid_width = rect.size.x;
            }
        }
        if !self.trash.open && !self.files.is_empty() && !self.library_duplicates_requested {
            self.library_duplicates_requested = true;
            self.library_duplicates_pending = true;
            self.request(cx, Request::LibraryDuplicateGroups(self.revision));
        }
        if self.updated && !self.trash.open && !self.loading && self.error.is_none() {
            self.updated = false;
            if self.files.len() < PAGE_SIZE {
                self.page_mode = PageMode::Scan;
                self.loading = true;
                self.request(
                    cx,
                    Request::Page(self.revision, self.query.clone(), 0, self.offline),
                );
            } else {
                self.refresh = true;
            }
        }
        let content_height = if self.files.is_empty() && !self.trash.open {
            328.
        } else {
            self.grid.as_ref().map_or(0., Grid::height) + 96.
        };
        let tip = (!self.trash.open
            && self.error.is_none()
            && self.total.is_some_and(|count| self.files.len() >= count)
            && self.setup_sources_tip())
        .then(|| {
            let width = rect.size.x;
            let grid_end = if self.files.is_empty() {
                content_height
            } else {
                self.grid.as_ref().map_or(0., Grid::height)
            };
            let y = grid_end + 16.;
            let height = self.setup_tip_height(cx, setup_hint::Tip::Sources, width);
            (y, height)
        });
        let bottom = (content_height - rect.size.y).max(0.);
        let visual_end = tip.map_or(content_height, |(top, height)| {
            (top + height + 96.).max(content_height)
        });
        self.scroll = self.scroll.clamp(0., (visual_end - rect.size.y).max(0.));
        let mut rect = rect;
        self.grid_scroll = if !self.trash.open {
            self.chrome.scroll_page(frame, &mut rect, self.scroll)
        } else {
            self.scroll
        };
        self.viewport = rect;
        let clip = self.scroll_clip(frame, rect, !self.trash.open && self.chrome.header_hidden());
        if !self.trash.open {
            let top = self.grid_scroll;
            let bottom = top + rect.size.y;
            let sources: Vec<_> = self
                .grid
                .iter()
                .flat_map(|grid| {
                    grid.visible(
                        (top - grid_motion::MARGIN).max(0.),
                        bottom + grid_motion::MARGIN,
                    )
                })
                .filter_map(|tile| {
                    let file = self.files.get(tile.index)?;
                    if self.library_video.has_entry(&file.id) {
                        return None;
                    }
                    grid_motion::library_source(file)
                })
                .collect();
            for source in sources {
                self.grid_motion.observe(source);
            }
            // React's masonry keeps two extra tiles in each lane around its viewport.
            const VIDEO_OVERSCAN: usize = 2;
            let files = &self.files;
            let nearby = self
                .grid
                .iter()
                .flat_map(|grid| {
                    grid.nearby(
                        self.grid_scroll,
                        self.grid_scroll + rect.size.y,
                        VIDEO_OVERSCAN,
                    )
                })
                .filter_map(|tile| files.get(tile.index).map(|file| file.id.as_str()));
            for (id, token) in self.library_video.retain(cx, nearby) {
                self.request(
                    cx,
                    Request::ReleaseOriginal(OriginalTarget::Tile(token), id),
                );
            }
        }
        let visible: Vec<_> = self.grid_tiles_in(clip).copied().collect();
        if !self.trash.open {
            self.draw_selection_layer(cx, &visible)
        }
        cx.begin_turtle(
            Walk {
                abs_pos: Some(clip.pos),
                width: Size::Fixed(clip.size.x.max(0.)),
                height: Size::Fixed(clip.size.y.max(0.)),
                ..Default::default()
            },
            Layout::default(),
        );
        if self.grid.is_some() {
            if self.total.is_some() || self.error.is_some() {
                let thumbnails: HashSet<_> = visible
                    .iter()
                    .filter_map(|tile| self.files[tile.index].thumb_path.as_deref())
                    .collect();
                self.images
                    .retain(|name, _| thumbnails.contains(name.as_str()));
            }
            let limit = visible.len();
            let now = chrono::Utc::now();
            for tile in visible {
                let r = self.grid_tile_bounds(&tile);
                let r = if self.trash.open {
                    self.draw_trash_row(cx, r, tile.index);
                    Rect {
                        pos: r.pos + dvec2(trash::ROW_INSET, trash::THUMB_TOP),
                        size: dvec2(trash::THUMB, trash::THUMB),
                    }
                } else {
                    r
                };
                let name = self.files[tile.index].thumb_path.as_ref();
                if let Some(image) = name.and_then(|name| self.images.get(name)?.as_ref()) {
                    draw_thumbnail(cx, &mut self.picture, image, r);
                } else if let Some(name) = name {
                    self.placeholder.draw_abs(cx, r);
                    if self.pending.len() < limit
                        && !self.images.contains_key(name)
                        && self.pending.insert(name.clone())
                    {
                        self.request(cx, Request::Thumb(self.revision, name.clone()));
                    }
                } else if !self.trash.open {
                    self.draw_library_no_preview(cx, r, tile.index);
                } else {
                    self.placeholder.draw_abs(cx, r);
                }
                if !self.trash.open {
                    let file = &self.files[tile.index];
                    let inline = file.media_type.as_deref() == Some("VIDEO")
                        && file.thumb_path.is_some()
                        && self.draw_library_video(cx, r, tile.index);
                    if !self.library_video.has_entry(&self.files[tile.index].id) {
                        if let Some(source) = grid_motion::library_source(&self.files[tile.index]) {
                            self.grid_motion.draw(cx, &source, r, &mut self.picture);
                        }
                    }
                    self.draw_library_badges(cx, r, tile.index);
                    self.draw_library_duration(cx, r, tile.index, inline);
                    self.draw_library_sources(cx, r, tile.index);
                    self.draw_library_star(cx, r, tile.index, now, inline);
                }
                if !self.trash.open && self.selection.ids.contains(&self.files[tile.index].id) {
                    self.selected_check(cx, r, tile.index);
                }
            }
            if self.total.is_none() || self.scroll >= bottom {
                self.request_library_page(cx);
            }
        }
        if self.files.is_empty() && !self.trash.open {
            let old_text = self.empty_text.color;
            self.empty_text.color = Vec4f::from_u32(self.palette().muted_foreground);
            self.draw_empty(cx, rect, frame);
            self.empty_text.color = old_text;
        } else if let Some(e) = self.error.as_ref().filter(|_| !self.trash.open) {
            self.message.draw_abs(cx, rect.pos, e);
        } else if self.files.is_empty() && self.trash.open {
            let old_color = self.message.color;
            self.message.color = Vec4f::from_u32(self.palette().muted_foreground);
            self.message.draw_abs(
                cx,
                rect.pos + dvec2(trash::ROW_INSET, trash::THUMB_TOP),
                if self.loading {
                    "Loading…"
                } else {
                    "The trash is empty."
                },
            );
            self.message.color = old_color;
        }

        if let Some((top, height)) = tip {
            self.draw_setup_tip(
                cx,
                setup_hint::Tip::Sources,
                Rect {
                    pos: rect.pos + dvec2(0., top - self.grid_scroll),
                    size: dvec2(rect.size.x, height),
                },
                rect,
            );
        }
        let grid_end = self.grid.as_ref().map_or(0., Grid::height);
        let gap = if self.trash.open { 12. } else { 16. };
        let top = rect.pos.y + grid_end + gap - self.grid_scroll;
        self.draw_library_footer(cx, rect, frame, top);
        self.draw_trash_footer(cx, rect, frame, top);
        self.draw_trash_focus(cx);
        self.draw_library_refresh(cx, frame);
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
