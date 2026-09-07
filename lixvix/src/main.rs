use gtk::prelude::*;
use gtk::{
    Box as GtkBox, DropDown, FlowBox, Label, ListBox, Orientation, PolicyType, ScrolledWindow,
    SearchEntry, StringList,
};
use libadwaita::prelude::*;
use libadwaita as adw;
use serde::{Deserialize, Serialize};
use std::cell::Cell;
use std::collections::HashSet;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const AUTO_SCRIPTS_REPO: &str = "shirushimori/lix-fix";
const AUTO_SCRIPTS_DIR: &str = "auto-scripts";
const APP_ID: &str = "com.example.lixvix";
const PAGE_SIZE: usize = 10;

#[derive(Clone, Debug, Serialize, Deserialize)]
struct ScriptInfo {
    name: String,
    description: String,
    usage: String,
    tags: String,
    url: String,
    #[serde(default)]
    version: String,
    #[serde(default)]
    author: String,
    #[serde(default)]
    use_sudo: bool,
    #[serde(default)]
    content: String,
}

#[derive(Deserialize)]
struct GitDirEntry {
    name: String,
    download_url: String,
}

type ScriptResult = Result<Vec<ScriptInfo>, String>;

#[derive(Clone)]
struct AutoscriptState {
    store: Rc<std::cell::RefCell<Vec<ScriptInfo>>>,
    filtered: Rc<std::cell::RefCell<Vec<ScriptInfo>>>,
    rendered: Rc<Cell<usize>>,
    query: Rc<std::cell::RefCell<String>>,
    sudo_idx: Rc<Cell<u32>>,
    tag_filter: Rc<std::cell::RefCell<Option<String>>>,
    tags_items: Rc<std::cell::RefCell<Vec<String>>>,
    tags_dd: gtk::DropDown,
}

fn main() -> glib::ExitCode {
    gio::resources_register_include!("icons.gresource")
        .expect("failed to register icon resources");

    let app = adw::Application::builder()
        .application_id(APP_ID)
        .build();

    app.connect_activate(build_ui);

    app.run()
}

fn make_page(title: &str) -> GtkBox {
    let label = Label::builder()
        .label(title)
        .css_classes(vec!["title-1"])
        .halign(gtk::Align::Start)
        .build();

    let content = GtkBox::builder()
        .orientation(Orientation::Vertical)
        .spacing(12)
        .margin_top(24)
        .margin_bottom(24)
        .margin_start(24)
        .margin_end(24)
        .build();

    content.append(&label);
    content
}

fn app_icon(pixel_size: i32) -> gtk::Image {
    gtk::Image::builder()
        .icon_name(APP_ID)
        .pixel_size(pixel_size)
        .build()
}

fn make_about_page() -> GtkBox {
    let content = GtkBox::builder()
        .orientation(Orientation::Vertical)
        .spacing(12)
        .margin_top(48)
        .margin_bottom(24)
        .margin_start(24)
        .margin_end(24)
        .valign(gtk::Align::Center)
        .build();

    let icon = app_icon(96);
    let name = Label::builder()
        .label("LixVix")
        .css_classes(vec!["title-1"])
        .halign(gtk::Align::Center)
        .build();
    let tagline = Label::builder()
        .label("Browse, bookmark and run commentary-driven auto-scripts.")
        .css_classes(vec!["dim-label"])
        .halign(gtk::Align::Center)
        .wrap(true)
        .build();
    let credit = Label::builder()
        .label("App icon: yet-another-monochrome-icon-set (YAMIS)")
        .css_classes(vec!["caption"])
        .halign(gtk::Align::Center)
        .build();

    content.append(&icon);
    content.append(&name);
    content.append(&tagline);
    content.append(&credit);
    content
}

fn build_ui(app: &adw::Application) {
    let provider = gtk::CssProvider::new();
    provider.load_from_string(
        "window.csd { border-radius: 0px; }
         headerbar { padding: 0px; min-height: 0px; border: none; }",
    );
    gtk::style_context_add_provider_for_display(
        &gtk::gdk::Display::default().unwrap(),
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );

    gtk::IconTheme::for_display(&gtk::gdk::Display::default().unwrap())
        .add_resource_path("/com/example/lixvix/icons");

    let nav = adw::NavigationView::new();

    let main_stack = adw::ViewStack::new();
    let home = make_home_page(nav.clone());
    let browse = make_browse_page(nav.clone());
    let about = make_about_page();

    main_stack.add_titled_with_icon(&home, Some("home"), "Home", "go-home-symbolic");
    main_stack.add_titled_with_icon(
        &browse,
        Some("browse"),
        "Browse",
        "folder-symbolic",
    );
    main_stack.add_titled_with_icon(
        &about,
        Some("about"),
        "About",
        "help-about-symbolic",
    );

    let main_switcher = adw::ViewSwitcher::builder()
        .stack(&main_stack)
        .build();
    main_switcher.set_policy(adw::ViewSwitcherPolicy::Narrow);

    let header = adw::HeaderBar::builder()
        .title_widget(&main_switcher)
        .build();

    let root_toolbar = adw::ToolbarView::builder()
        .content(&main_stack)
        .build();
    root_toolbar.add_top_bar(&header);

    let root_page = adw::NavigationPage::builder()
        .title("LixVix")
        .child(&root_toolbar)
        .build();
    nav.add(&root_page);

    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("LixVix")
        .default_width(1020)
        .default_height(600)
        .content(&nav)
        .build();

    window.set_icon_name(Some(APP_ID));
    window.present();
}

fn make_browse_page(nav: adw::NavigationView) -> GtkBox {
    let browse_stack = adw::ViewStack::new();

    let autoscripts = make_autoscripts_page(nav);
    let apps = make_page("Apps");
    let community = make_page("Community Things");

    browse_stack.add_titled_with_icon(
        &autoscripts,
        Some("autoscripts"),
        "AutoScripts",
        "utilities-terminal-symbolic",
    );
    browse_stack.add_titled_with_icon(
        &apps,
        Some("apps"),
        "Apps",
        "applications-utilities-symbolic",
    );
    browse_stack.add_titled_with_icon(
        &community,
        Some("community"),
        "Community Things",
        "system-users-symbolic",
    );

    let browse_switcher = adw::ViewSwitcher::builder()
        .stack(&browse_stack)
        .build();
    browse_switcher.set_policy(adw::ViewSwitcherPolicy::Narrow);

    let browse_content = GtkBox::builder()
        .orientation(Orientation::Vertical)
        .build();
    browse_content.append(&browse_switcher);
    browse_content.append(&browse_stack);

    browse_content
}

fn make_autoscripts_page(nav: adw::NavigationView) -> GtkBox {
    let content = GtkBox::builder()
        .orientation(Orientation::Vertical)
        .spacing(12)
        .margin_top(24)
        .margin_bottom(24)
        .margin_start(24)
        .margin_end(24)
        .build();

    let title = Label::builder()
        .label("AutoScripts")
        .css_classes(vec!["title-1"])
        .halign(gtk::Align::Start)
        .build();

    let hint = Label::builder()
        .label(format!(
            "Scripts loaded from github.com/{AUTO_SCRIPTS_REPO}/{AUTO_SCRIPTS_DIR}.\nEach script's leading comments define its name, description and sudo requirement."
        ))
        .css_classes(vec!["dim-label"])
        .halign(gtk::Align::Start)
        .wrap(true)
        .build();
    let hint_row = GtkBox::builder()
        .orientation(Orientation::Horizontal)
        .spacing(4)
        .build();
    hint_row.append(&hint);

    let info_button = gtk::Button::builder()
        .icon_name("help-about-symbolic")
        .css_classes(vec!["flat"])
        .tooltip_text("Show the expected comment format")
        .build();

    let template_label = Label::builder()
        .label(SCRIPT_TEMPLATE)
        .css_classes(vec!["monospace"])
        .halign(gtk::Align::Start)
        .selectable(true)
        .wrap(true)
        .build();
    let template_pad = GtkBox::builder()
        .orientation(Orientation::Vertical)
        .margin_top(12)
        .margin_bottom(12)
        .margin_start(16)
        .margin_end(16)
        .build();
    template_pad.append(&template_label);

    let popover = gtk::Popover::builder()
        .child(&template_pad)
        .build();
    popover.set_parent(&info_button);
    info_button.connect_clicked(move |_| popover.popup());

    hint_row.append(&info_button);

    let status = Label::builder()
        .label("Loading scripts…")
        .css_classes(vec!["dim-label"])
        .halign(gtk::Align::Start)
        .build();

    // --- search + filters --------------------------------------------------

    let search = SearchEntry::builder()
        .placeholder_text("Search scripts…")
        .hexpand(true)
        .build();

    let sudo_model = StringList::new(&["All scripts", "Requires sudo", "No sudo"]);
    let sudo_dd = DropDown::builder()
        .model(&sudo_model)
        .selected(0)
        .tooltip_text("Filter by sudo requirement")
        .build();

    let tags_model_init = StringList::new(&["All tags"]);
    let tags_dd = DropDown::builder()
        .model(&tags_model_init)
        .selected(0)
        .tooltip_text("Filter by tag")
        .build();

    let filter_row = GtkBox::builder()
        .orientation(Orientation::Horizontal)
        .spacing(8)
        .build();
    filter_row.append(&search);
    filter_row.append(&sudo_dd);
    filter_row.append(&tags_dd);

    // --- cards --------------------------------------------------------------

    let flow = FlowBox::new();
    flow.set_min_children_per_line(2);
    flow.set_max_children_per_line(2);
    flow.set_row_spacing(12);
    flow.set_column_spacing(12);
    flow.set_selection_mode(gtk::SelectionMode::None);
    flow.set_valign(gtk::Align::Start);
    flow.set_activate_on_single_click(true);

    let scroller = ScrolledWindow::builder()
        .hscrollbar_policy(PolicyType::Never)
        .vexpand(true)
        .build();
    scroller.set_child(Some(&flow));

    let load_more = gtk::Button::builder()
        .label("Show more…")
        .css_classes(vec!["suggested-action"])
        .halign(gtk::Align::Center)
        .visible(false)
        .build();

    // --- state --------------------------------------------------------------

    let state = AutoscriptState {
        store: Rc::new(std::cell::RefCell::new(Vec::new())),
        filtered: Rc::new(std::cell::RefCell::new(Vec::new())),
        rendered: Rc::new(Cell::new(0)),
        query: Rc::new(std::cell::RefCell::new(String::new())),
        sudo_idx: Rc::new(Cell::new(0)),
        tag_filter: Rc::new(std::cell::RefCell::new(None)),
        tags_items: Rc::new(std::cell::RefCell::new(vec!["All tags".to_string()])),
        tags_dd: tags_dd.clone(),
    };

    let filtered_click = Rc::clone(&state.filtered);
    let nav_click = nav.clone();
    flow.connect_child_activated(move |_flow, child| {
        let index = child.index().max(0) as usize;
        let script = filtered_click.borrow().get(index).cloned();
        if let Some(script) = script {
            push_script_detail(&nav_click, &script);
        }
    });

    // --- signal wiring ------------------------------------------------------

    {
        let flow = flow.clone();
        let state = state.clone();
        let load_more = load_more.clone();
        let status = status.clone();
        search.connect_search_changed(move |entry| {
            *state.query.borrow_mut() = entry.text().to_string();
            apply_filters_and_render(&flow, &state, &load_more, &status);
        });
    }

    {
        let flow = flow.clone();
        let state = state.clone();
        let load_more = load_more.clone();
        let status = status.clone();
        sudo_dd.connect_selected_notify(move |dd| {
            state.sudo_idx.set(dd.selected());
            apply_filters_and_render(&flow, &state, &load_more, &status);
        });
    }

    {
        let flow = flow.clone();
        let state = state.clone();
        let load_more = load_more.clone();
        let status = status.clone();
        let dd = tags_dd.clone();
        tags_dd.connect_selected_notify(move |_| {
            let idx = dd.selected() as usize;
            *state.tag_filter.borrow_mut() = if idx == 0 {
                None
            } else {
                state.tags_items.borrow().get(idx).cloned()
            };
            apply_filters_and_render(&flow, &state, &load_more, &status);
        });
    }

    {
        let flow = flow.clone();
        let state = state.clone();
        let status = status.clone();
        let load_more_btn = load_more.clone();
        load_more.clone().connect_clicked(move |_| {
            let more = append_more_scripts(&flow, &state, &state.rendered);
            update_status(&status, &state.filtered, &state.rendered);
            if more {
                load_more_btn.set_visible(true);
            } else {
                load_more_btn.set_visible(false);
            }
        });
    }

    content.append(&title);
    content.append(&hint_row);
    content.append(&filter_row);
    content.append(&scroller);
    content.append(&load_more);
    content.append(&status);

    *state.store.borrow_mut() = load_cached_scripts();
    rebuild_tag_model(&state);
    apply_filters_and_render(&flow, &state, &load_more, &status);
    refresh_scripts(&flow, &state, &load_more, &status);

    content
}

fn make_home_page(nav: adw::NavigationView) -> GtkBox {
    let content = GtkBox::builder()
        .orientation(Orientation::Vertical)
        .spacing(12)
        .margin_top(24)
        .margin_bottom(24)
        .margin_start(24)
        .margin_end(24)
        .build();

    let brand = GtkBox::builder()
        .orientation(Orientation::Horizontal)
        .spacing(12)
        .build();
    brand.append(&app_icon(48));
    let title = Label::builder()
        .label("LixVix")
        .css_classes(vec!["title-1"])
        .halign(gtk::Align::Start)
        .build();
    brand.append(&title);
    content.append(&brand);

    let subtitle = Label::builder()
        .label("Your scripts at a glance — run them, bookmark them, keep them close.")
        .css_classes(vec!["dim-label"])
        .halign(gtk::Align::Start)
        .wrap(true)
        .build();
    content.append(&subtitle);

    let columns = GtkBox::builder()
        .orientation(Orientation::Horizontal)
        .spacing(16)
        .build();

    let recent_box = GtkBox::builder()
        .orientation(Orientation::Vertical)
        .spacing(8)
        .hexpand(true)
        .vexpand(true)
        .build();
    let recent_title = Label::builder()
        .label("Recent scripts")
        .css_classes(vec!["heading"])
        .halign(gtk::Align::Start)
        .build();
    let recent_list = ListBox::new();
    recent_list.set_selection_mode(gtk::SelectionMode::None);
    recent_list.add_css_class("boxed-list");
    recent_box.append(&recent_title);
    recent_box.append(&recent_list);

    let recents_store: Rc<std::cell::RefCell<Vec<ScriptInfo>>> =
        Rc::new(std::cell::RefCell::new(Vec::new()));
    let recents_rendered: Rc<Cell<usize>> = Rc::new(Cell::new(0));
    let recent_more = adw::ActionRow::builder()
        .title("Show more…")
        .css_classes(vec!["card"])
        .build();
    recent_more.set_activatable(true);
    recent_more.set_visible(false);
    {
        let list = recent_list.clone();
        let store = Rc::clone(&recents_store);
        let rendered = Rc::clone(&recents_rendered);
        let row = recent_more.clone();
        let nav = nav.clone();
        recent_more.connect_activated(move |_| {
            append_list_more(&list, &store, &nav, &rendered, &row);
        });
    }

    let bookmarks_box = GtkBox::builder()
        .orientation(Orientation::Vertical)
        .spacing(8)
        .hexpand(true)
        .vexpand(true)
        .build();
    let bookmarks_title = Label::builder()
        .label("Bookmarked")
        .css_classes(vec!["heading"])
        .halign(gtk::Align::Start)
        .build();
    let bookmarks_list = ListBox::new();
    bookmarks_list.set_selection_mode(gtk::SelectionMode::None);
    bookmarks_list.add_css_class("boxed-list");
    bookmarks_box.append(&bookmarks_title);
    bookmarks_box.append(&bookmarks_list);

    let bookmarks_store: Rc<std::cell::RefCell<Vec<ScriptInfo>>> =
        Rc::new(std::cell::RefCell::new(Vec::new()));
    let bookmarks_rendered: Rc<Cell<usize>> = Rc::new(Cell::new(0));
    let bookmark_more = adw::ActionRow::builder()
        .title("Show more…")
        .css_classes(vec!["card"])
        .build();
    bookmark_more.set_activatable(true);
    bookmark_more.set_visible(false);
    {
        let list = bookmarks_list.clone();
        let store = Rc::clone(&bookmarks_store);
        let rendered = Rc::clone(&bookmarks_rendered);
        let row = bookmark_more.clone();
        let nav = nav.clone();
        bookmark_more.connect_activated(move |_| {
            append_list_more(&list, &store, &nav, &rendered, &row);
        });
    }

    columns.append(&recent_box);
    columns.append(&bookmarks_box);
    content.append(&columns);

    let recents = recent_list.clone();
    let bookmarks = bookmarks_list.clone();
    let nav_list = nav.clone();
    let map_recents_store = Rc::clone(&recents_store);
    let map_recents_rendered = Rc::clone(&recents_rendered);
    let map_recent_more = recent_more.clone();
    let map_bookmarks_store = Rc::clone(&bookmarks_store);
    let map_bookmarks_rendered = Rc::clone(&bookmarks_rendered);
    let map_bookmark_more = bookmark_more.clone();
    content.connect_map(move |_| {
        let recent = load_recent_scripts();
        *map_recents_store.borrow_mut() = recent.clone();
        fill_list(
            &recents,
            &recent,
            &nav_list,
            &map_recents_rendered,
            &map_recent_more,
        );
        let bookmarked = load_bookmarked_scripts();
        *map_bookmarks_store.borrow_mut() = bookmarked.clone();
        fill_list(
            &bookmarks,
            &bookmarked,
            &nav_list,
            &map_bookmarks_rendered,
            &map_bookmark_more,
        );
    });

    let recent = load_recent_scripts();
    *recents_store.borrow_mut() = recent.clone();
    fill_list(&recent_list, &recent, &nav, &recents_rendered, &recent_more);
    let bookmarked = load_bookmarked_scripts();
    *bookmarks_store.borrow_mut() = bookmarked.clone();
    fill_list(
        &bookmarks_list,
        &bookmarked,
        &nav,
        &bookmarks_rendered,
        &bookmark_more,
    );

    content
}

fn push_script_detail(nav: &adw::NavigationView, script: &ScriptInfo) {
    let detail = build_detail_page(script.clone());
    let page = adw::NavigationPage::builder()
        .title(&script.name)
        .child(&detail)
        .build();
    nav.push(&page);
}

fn build_detail_page(script: ScriptInfo) -> GtkBox {
    let header = adw::HeaderBar::builder()
        .show_back_button(true)
        .build();

    let sudo_badge = Label::builder()
        .label(if script.use_sudo {
            "Requires sudo"
        } else {
            "No sudo needed"
        })
        .css_classes(vec!["tag"])
        .halign(gtk::Align::Start)
        .build();

    let name = Label::builder()
        .label(&script.name)
        .css_classes(vec!["title-1"])
        .halign(gtk::Align::Start)
        .build();

    let tags = Label::builder()
        .label(&script.tags)
        .css_classes(vec!["dim-label"])
        .halign(gtk::Align::Start)
        .build();

    let meta = GtkBox::builder()
        .orientation(Orientation::Horizontal)
        .spacing(8)
        .build();
    let mut meta_chips: Vec<Label> = Vec::new();
    if !script.version.is_empty() {
        meta_chips.push(
            Label::builder()
                .label(format!("v{}", script.version))
                .css_classes(vec!["tag"])
                .build(),
        );
    }
    if !script.author.is_empty() {
        meta_chips.push(
            Label::builder()
                .label(format!("by {}", script.author))
                .css_classes(vec!["tag"])
                .build(),
        );
    }
    for chip in &meta_chips {
        meta.append(chip);
    }

    let description = Label::builder()
        .label(&script.description)
        .css_classes(vec!["body"])
        .halign(gtk::Align::Start)
        .wrap(true)
        .xalign(0.0)
        .build();

    let usage = Label::builder()
        .label(&script.usage)
        .css_classes(vec!["monospace"])
        .halign(gtk::Align::Start)
        .selectable(true)
        .wrap(true)
        .build();

    let source = Label::builder()
        .label(&script.content)
        .css_classes(vec!["monospace"])
        .halign(gtk::Align::Start)
        .selectable(true)
        .wrap(true)
        .build();
    let source_row = adw::ExpanderRow::builder()
        .title("Script source")
        .subtitle("Full content as fetched")
        .build();
    source_row.add_row(&source);

    let run_button = gtk::Button::builder()
        .label("Run Script")
        .css_classes(vec!["suggested-action"])
        .build();
    run_button.set_sensitive(!script.content.is_empty());
    let running = script.clone();
    run_button.connect_clicked(move |_| run_script(&running));

    let open_button = gtk::Button::builder()
        .label("Open Source")
        .css_classes(vec!["flat"])
        .tooltip_text("Open the script on GitHub")
        .build();
    let open_url = script.url.clone();
    open_button.connect_clicked(move |_| {
        let _ = gio::AppInfo::launch_default_for_uri(&open_url, None::<&gio::AppLaunchContext>);
    });

    let copy_button = gtk::Button::builder()
        .label("Copy Source")
        .css_classes(vec!["flat"])
        .tooltip_text("Copy the full script to the clipboard")
        .build();
    let copy_content = script.content.clone();
    copy_button.connect_clicked(move |btn| {
        let display = btn.display();
        display.clipboard().set_text(&copy_content);
    });

    let bookmarked = load_bookmarks().contains(&script.name);
    let bookmark_button = gtk::ToggleButton::builder()
        .label(if bookmarked { "Bookmarked ★" } else { "Bookmark" })
        .active(bookmarked)
        .build();
    let bookmark_name = script.name.clone();
    bookmark_button.connect_toggled(move |btn| {
        let now = toggle_bookmark(&bookmark_name);
        btn.set_label(if now { "Bookmarked ★" } else { "Bookmark" });
    });

    let actions = GtkBox::builder()
        .orientation(Orientation::Horizontal)
        .spacing(8)
        .build();
    actions.append(&run_button);
    actions.append(&open_button);
    actions.append(&copy_button);
    actions.append(&bookmark_button);

    let body = GtkBox::builder()
        .orientation(Orientation::Vertical)
        .spacing(12)
        .margin_top(12)
        .margin_bottom(24)
        .margin_start(24)
        .margin_end(24)
        .build();

    body.append(&name);
    if !script.tags.is_empty() {
        body.append(&tags);
    }
    if !meta_chips.is_empty() {
        body.append(&meta);
    }
    body.append(&sudo_badge);
    body.append(&description);
    body.append(&usage);
    body.append(&actions);
    body.append(&source_row);

    let scroller = ScrolledWindow::builder()
        .hscrollbar_policy(PolicyType::Never)
        .vexpand(true)
        .build();
    scroller.set_child(Some(&body));

    let toolbar = adw::ToolbarView::builder()
        .content(&scroller)
        .build();
    toolbar.add_top_bar(&header);

    let outer = GtkBox::builder().orientation(Orientation::Vertical).build();
    outer.append(&toolbar);
    outer
}

fn run_script(script: &ScriptInfo) {
    if script.content.is_empty() {
        return;
    }
    let name_slug = slugify(&script.name);
    let path = cache_dir().join("scripts").join(format!("{name_slug}.sh"));
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if std::fs::write(&path, &script.content).is_err() {
        return;
    }
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).ok();

    mark_recent(&script.name);

    let command = if script.use_sudo {
        format!("sudo bash {}", sh_quote(&path.to_string_lossy()))
    } else {
        format!("bash {}", sh_quote(&path.to_string_lossy()))
    };

    run_in_terminal(&command);
}

fn run_in_terminal(command: &str) {
    if let Some(terminal) = find_terminal() {
        let quoted = command.replace('\'', "'\\''");
        let full = match terminal.as_str() {
            "gnome-terminal" => {
                format!("gnome-terminal -- bash -c '{quoted}; exec bash'")
            }
            _ => format!("{terminal} -e bash -c '{quoted}; exec bash'"),
        };
        let _ = glib::spawn_command_line_async(&full);
    } else {
        let _ = glib::spawn_command_line_async(command);
    }
}

fn find_terminal() -> Option<String> {
    const CANDIDATES: [&str; 7] = [
        "x-terminal-emulator",
        "xfce4-terminal",
        "gnome-terminal",
        "konsole",
        "kitty",
        "alacritty",
        "xterm",
    ];

    let is_executable = |name: &str| -> bool {
        std::env::var("PATH")
            .unwrap_or_default()
            .split(':')
            .filter(|p| !p.is_empty())
            .map(|p| PathBuf::from(p).join(name))
            .any(|p| p.is_file())
    };

    if let Ok(terminal) = std::env::var("TERMINAL")
            && is_executable(&terminal)
        {
            return Some(terminal);
        }
    CANDIDATES
        .iter()
        .find(|c| is_executable(c))
        .map(|c| c.to_string())
}

fn refresh_scripts(
    flow: &FlowBox,
    state: &AutoscriptState,
    load_more: &gtk::Button,
    status: &Label,
) {
    let result: std::sync::Arc<std::sync::Mutex<Option<ScriptResult>>> =
        std::sync::Arc::new(std::sync::Mutex::new(None));
    let worker_result = std::sync::Arc::clone(&result);
    let (done_tx, done_rx) = std::sync::mpsc::channel::<()>();

    let flow = flow.clone();
    let state = state.clone();
    let load_more = load_more.clone();
    let status = status.clone();

    std::thread::spawn(move || {
        *worker_result.lock().unwrap() = Some(fetch_scripts());
        let _ = done_tx.send(());
    });

    glib::idle_add_local(move || {
        let finished = matches!(
            done_rx.try_recv(),
            Ok(()) | Err(std::sync::mpsc::TryRecvError::Disconnected)
        );
        if !finished {
            return glib::ControlFlow::Continue;
        }

        match result.lock().unwrap().take() {
            Some(Ok(scripts)) => {
                *state.store.borrow_mut() = scripts.clone();
                save_cached_scripts(&scripts);
                rebuild_tag_model(&state);
                apply_filters_and_render(&flow, &state, &load_more, &status);
            }
            Some(Err(e)) => {
                status.set_label(&format!("Failed to load scripts: {e}"));
                status.remove_css_class("dim-label");
                status.add_css_class("error");
            }
            None => {
                status.set_label("Script refresh returned no data.");
                status.remove_css_class("dim-label");
                status.add_css_class("error");
            }
        }
        glib::ControlFlow::Break
    });
}

fn render_cards(
    flow: &FlowBox,
    scripts: &[ScriptInfo],
    rendered: &Rc<Cell<usize>>,
    load_more: &gtk::Button,
) {
    while let Some(child) = flow.first_child() {
        flow.remove(&child);
    }

    let n = scripts.len().min(PAGE_SIZE);
    rendered.set(n);
    for script in &scripts[..n] {
        flow.append(&script_card_row(script));
    }

    load_more.set_visible(n < scripts.len());
}

fn append_more_scripts(
    flow: &FlowBox,
    state: &AutoscriptState,
    rendered: &Rc<Cell<usize>>,
) -> bool {
    let scripts = state.filtered.borrow();
    let start = rendered.get();
    if start >= scripts.len() {
        return false;
    }
    let end = (start + PAGE_SIZE).min(scripts.len());
    rendered.set(end);
    for script in &scripts[start..end] {
        flow.append(&script_card_row(script));
    }
    end < scripts.len()
}

fn update_status(
    status: &Label,
    filtered: &Rc<std::cell::RefCell<Vec<ScriptInfo>>>,
    rendered: &Rc<Cell<usize>>,
) {
    let total = filtered.borrow().len();
    let shown = rendered.get();
    status.set_label(&format!("Showing {shown} of {total} scripts — tap a card for details."));
    status.remove_css_class("error");
    status.add_css_class("dim-label");
}

fn apply_filters(
    scripts: &[ScriptInfo],
    query: &str,
    sudo_idx: u32,
    tag: Option<&str>,
) -> Vec<ScriptInfo> {
    let q = query.trim().to_lowercase();
    scripts
        .iter()
        .filter(|s| match sudo_idx {
            1 => s.use_sudo,
            2 => !s.use_sudo,
            _ => true,
        })
        .filter(|s| {
            tag.is_none_or(|t| s.tags.split(',').any(|x| x.trim().eq_ignore_ascii_case(t)))
        })
        .filter(|s| {
            q.is_empty()
                || s.name.to_lowercase().contains(&q)
                || s.description.to_lowercase().contains(&q)
                || s.tags.to_lowercase().contains(&q)
                || s.usage.to_lowercase().contains(&q)
                || s.author.to_lowercase().contains(&q)
        })
        .cloned()
        .collect()
}

fn apply_filters_and_render(
    flow: &FlowBox,
    state: &AutoscriptState,
    load_more: &gtk::Button,
    status: &Label,
) {
    let scripts = apply_filters(
        &state.store.borrow(),
        &state.query.borrow(),
        state.sudo_idx.get(),
        state.tag_filter.borrow().as_deref(),
    );
    *state.filtered.borrow_mut() = scripts;
    render_cards(flow, &state.filtered.borrow(), &state.rendered, load_more);
    update_status(status, &state.filtered, &state.rendered);
}

fn rebuild_tag_model(state: &AutoscriptState) {
    let scripts = state.store.borrow();
    let mut real: Vec<String> = Vec::new();
    let mut seen = HashSet::new();
    for s in scripts.iter() {
        for t in s.tags.split(',') {
            let t = t.trim();
            if t.is_empty() {
                continue;
            }
            if seen.insert(t.to_lowercase()) {
                real.push(t.to_string());
            }
        }
    }
    real.sort_by_key(|t| t.to_lowercase());

    let mut items: Vec<String> = Vec::with_capacity(real.len() + 1);
    items.push("All tags".to_string());
    items.extend(real);

    let strs: Vec<&str> = items.iter().map(String::as_str).collect();
    let model = StringList::new(&strs);
    state.tags_dd.set_model(Some(&model));
    *state.tags_items.borrow_mut() = items.clone();

    let selected = match state.tag_filter.borrow().as_deref() {
        None => 0,
        Some(f) => items.iter().position(|i| i == f).unwrap_or(0) as u32,
    };
    state.tags_dd.set_selected(selected);
}

fn script_card_row(script: &ScriptInfo) -> adw::ActionRow {
    let mut subtitle = script.description.clone();
    if script.use_sudo && !subtitle.is_empty() {
        subtitle = format!("Requires sudo · {subtitle}");
    }

    let row = adw::ActionRow::builder()
        .title(&script.name)
        .subtitle(&subtitle)
        .css_classes(vec!["card"])
        .height_request(96)
        .build();

    row.set_activatable(true);
    row
}

fn fill_list(
    list: &ListBox,
    scripts: &[ScriptInfo],
    nav: &adw::NavigationView,
    rendered: &Rc<Cell<usize>>,
    load_more: &adw::ActionRow,
) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
    if scripts.is_empty() {
        let row = Label::builder()
            .label("Nothing here yet.")
            .css_classes(vec!["dim-label"])
            .build();
        let empty = adw::ActionRow::builder().build();
        empty.set_activatable(false);
        empty.add_suffix(&row);
        list.append(&empty);
        rendered.set(0);
        load_more.set_visible(false);
        return;
    }

    let n = scripts.len().min(PAGE_SIZE);
    rendered.set(n);
    for script in &scripts[..n] {
        append_list_row(list, script, nav);
    }

    if n < scripts.len() {
        load_more.set_title(&format!("Show {} more…", (scripts.len() - n).min(PAGE_SIZE)));
        load_more.set_visible(true);
        list.append(load_more);
    } else {
        load_more.set_visible(false);
    }
}

fn append_list_row(list: &ListBox, script: &ScriptInfo, nav: &adw::NavigationView) {
    let row = adw::ActionRow::builder()
        .title(&script.name)
        .subtitle(&script.description)
        .build();
    row.set_activatable(true);
    let script = script.clone();
    let nav = nav.clone();
    row.connect_activated(move |_| push_script_detail(&nav, &script));
    list.append(&row);
}

fn append_list_more(
    list: &ListBox,
    store: &Rc<std::cell::RefCell<Vec<ScriptInfo>>>,
    nav: &adw::NavigationView,
    rendered: &Rc<Cell<usize>>,
    load_more: &adw::ActionRow,
) {
    let scripts = store.borrow();
    let start = rendered.get();
    let end = (start + PAGE_SIZE).min(scripts.len());
    rendered.set(end);
    for script in &scripts[start..end] {
        append_list_row(list, script, nav);
    }
    if end < scripts.len() {
        load_more.set_title(&format!("Show {} more…", (scripts.len() - end).min(PAGE_SIZE)));
        load_more.set_visible(true);
        list.remove(load_more);
        list.append(load_more);
    } else {
        load_more.set_visible(false);
    }
}

fn fetch_scripts() -> ScriptResult {
    if gh_available() {
        match fetch_scripts_via_gh() {
            Ok(scripts) if !scripts.is_empty() => return Ok(scripts),
            Ok(_) => {}
            Err(e) => eprintln!("[lixvix] gh fetch failed, falling back to HTTP: {e}"),
        }
    }
    fetch_scripts_via_http()
}

fn gh_available() -> bool {
    std::process::Command::new("gh")
        .arg("auth")
        .arg("status")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn gh(args: &[&str]) -> Option<String> {
    let out = std::process::Command::new("gh")
        .args(args)
        .output()
        .ok()?;
    if out.status.success() {
        String::from_utf8(out.stdout).ok()
    } else {
        None
    }
}

fn fetch_scripts_via_gh() -> ScriptResult {
    let list_args = [
        "api",
        &format!(
            "repos/{AUTO_SCRIPTS_REPO}/contents/{AUTO_SCRIPTS_DIR}"
        ),
        "--jq",
        ".[] | select(.name | endswith(\".sh\")) | {name, download_url}",
    ];
    let listing = gh(&list_args).ok_or_else(|| "gh failed to list scripts".to_string())?;

    let mut scripts = Vec::new();
    for line in listing.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let entry: GitDirEntry = serde_json::from_str(line)
            .map_err(|e| format!("unable to parse gh output: {e}"))?;

        let raw_args = ["api", &entry.download_url];
        if let Some(content) = gh(&raw_args) {
            scripts.push(parse_script(&entry.name, &entry.download_url, &content));
        }
    }

    if scripts.is_empty() {
        return Err("no .sh scripts found in the repo folder".to_string());
    }

    scripts.sort_by_key(|s| s.name.to_lowercase());
    Ok(scripts)
}

fn fetch_scripts_via_http() -> ScriptResult {
    let client = reqwest::blocking::Client::builder()
        .user_agent(format!("LixVix/0.1 (+https://github.com/{AUTO_SCRIPTS_REPO})"))
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())?;

    let api_url = format!(
        "https://api.github.com/repos/{AUTO_SCRIPTS_REPO}/contents/{AUTO_SCRIPTS_DIR}"
    );

    let entries: Vec<GitDirEntry> = client
        .get(&api_url)
        .send()
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?
        .json()
        .map_err(|e| e.to_string())?;

    let mut scripts = Vec::new();
    for entry in entries {
        if !entry.name.ends_with(".sh") {
            continue;
        }
        let Ok(resp) = client.get(&entry.download_url).send() else {
            continue;
        };
        if resp.status().is_success()
            && let Ok(text) = resp.text()
        {
            scripts.push(parse_script(&entry.name, &entry.download_url, &text));
        }
    }

    scripts.sort_by_key(|s| s.name.to_lowercase());
    Ok(scripts)
}

fn parse_script(file_name: &str, url: &str, content: &str) -> ScriptInfo {
    const LABELS: [&str; 7] = [
        "name",
        "version",
        "author",
        "tags",
        "description",
        "usage",
        "sudo",
    ];

    let mut info = ScriptInfo {
        name: file_name.to_string(),
        description: String::new(),
        usage: String::new(),
        tags: String::new(),
        url: url.to_string(),
        version: String::new(),
        author: String::new(),
        use_sudo: false,
        content: content.to_string(),
    };

    let mut desc: Vec<String> = Vec::new();
    let mut usage: Vec<String> = Vec::new();
    let mut in_usage = false;

    for raw in content.lines() {
        let trimmed = raw.trim();
        if trimmed.starts_with("#!") {
            continue;
        }
        if !trimmed.starts_with('#') {
            break;
        }
        let line = trimmed.trim_start_matches('#').trim().to_string();
        if line.is_empty() {
            continue;
        }

        let (key, value) = match line.split_once(':') {
            Some((k, v)) => {
                let key = k.trim().replace(' ', "").to_lowercase();
                if LABELS.contains(&key.as_str()) {
                    (Some(key), v.trim().to_string())
                } else {
                    (None, line)
                }
            }
            None => (None, line),
        };

        match key.as_deref() {
            Some("name") => info.name = value,
            Some("tags") => info.tags = value,
            Some("sudo") => {
                info.use_sudo =
                    matches!(value.to_lowercase().as_str(), "true" | "yes" | "1" | "required")
            }
            Some("description") => {
                in_usage = false;
                if !value.is_empty() {
                    desc.push(value);
                }
            }
            Some("usage") => {
                in_usage = true;
                if !value.is_empty() {
                    usage.push(value);
                }
            }
            Some("version") => info.version = value,
            Some("author") => info.author = value,
            _ => {
                if in_usage {
                    if !value.is_empty() {
                        usage.push(value);
                    }
                } else {
                    desc.push(value);
                }
            }
        }
    }

    if !info.use_sudo && usage.join("\n").contains("sudo") {
        info.use_sudo = true;
    }

    info.description = desc.join("\n");
    info.usage = usage.join("\n");

    if info.name == file_name
        && let Some(first) = desc.first()
    {
        let candidate = first.trim().trim_end_matches(".sh");
        info.name = candidate.to_string();
    }

    info
}

// --- local persistence -----------------------------------------------------

fn cache_dir() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join(".cache/lixvix")
}

fn config_dir() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join(".config/lixvix")
}

fn scripts_cache_path() -> PathBuf {
    cache_dir().join("autoscripts.json")
}

fn bookmarks_path() -> PathBuf {
    config_dir().join("bookmarks.json")
}

fn recent_path() -> PathBuf {
    cache_dir().join("recent.json")
}

fn load_cached_scripts() -> Vec<ScriptInfo> {
    std::fs::read_to_string(scripts_cache_path())
        .ok()
        .and_then(|raw| serde_json::from_str::<Vec<ScriptInfo>>(&raw).ok())
        .unwrap_or_default()
}

fn save_cached_scripts(scripts: &[ScriptInfo]) {
    save_json(scripts_cache_path(), &serde_json::to_string(scripts).unwrap_or_default());
}

fn load_bookmarks() -> Vec<String> {
    std::fs::read_to_string(bookmarks_path())
        .ok()
        .and_then(|raw| serde_json::from_str::<Vec<String>>(&raw).ok())
        .unwrap_or_default()
}

fn toggle_bookmark(name: &str) -> bool {
    let mut bookmarks = load_bookmarks();
    let present = bookmarks.iter().any(|b| b == name);
    if present {
        bookmarks.retain(|b| b != name);
    } else {
        bookmarks.push(name.to_string());
    }
    bookmarks.sort();
    save_json(bookmarks_path(), &serde_json::to_string(&bookmarks).unwrap_or_default());
    !present
}

fn load_bookmarked_scripts() -> Vec<ScriptInfo> {
    let scripts = load_cached_scripts();
    load_bookmarks()
        .iter()
        .filter_map(|name| find_script(&scripts, name))
        .cloned()
        .collect()
}

fn load_recent() -> Vec<(String, u64)> {
    std::fs::read_to_string(recent_path())
        .ok()
        .and_then(|raw| serde_json::from_str::<Vec<(String, u64)>>(&raw).ok())
        .unwrap_or_default()
}

fn load_recent_scripts() -> Vec<ScriptInfo> {
    let scripts = load_cached_scripts();
    load_recent()
        .iter()
        .filter_map(|(name, _)| find_script(&scripts, name))
        .cloned()
        .collect()
}

fn mark_recent(name: &str) {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let mut recents: Vec<(String, u64)> = load_recent();
    recents.retain(|(n, _)| n != name);
    recents.insert(0, (name.to_string(), now));
    recents.truncate(25);
    save_json(recent_path(), &serde_json::to_string(&recents).unwrap_or_default());
}

fn find_script<'a>(scripts: &'a [ScriptInfo], name: &str) -> Option<&'a ScriptInfo> {
    scripts.iter().find(|s| s.name == name)
}

fn save_json(path: PathBuf, data: &str) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(path, data);
}

fn slugify(name: &str) -> String {
    name.chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect()
}

fn sh_quote(s: &str) -> String {
    format!("'{s}'")
}

const SCRIPT_TEMPLATE: &str = r#"#!/usr/bin/env bash
#
# The block right after the shebang is the script's "catalog card".
# LixVix parses these #-prefixed lines and shows them in the AutoScripts tab.
#
# Name: My First Auto Script
# Version: 1.0.0
# Author: Your Name Here
# Tags: system, cleanup, demo
# Sudo: true
# Description: One-line summary of what the script does.
# Extra description lines can follow, still prefixed with '# ', and they
# are appended under the Description. Lists also work:
#   - Requires: curl
#   - Safe to run repeatedly (idempotent)
#
# Usage: ./my-first-auto-script.sh [options]
#   -h, --help      Show this help and exit.
#   -v, --version   Print the version and exit.
#
# Anything after the Usage section is not part of the header."#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_labeled_header() {
        let content = r#"#!/usr/bin/env bash
# Name: Fix Codec H.264
# Version: 2.1.0
# Author: Alice
# Tags: codec, multimedia
# Sudo: true
# Description: Installs multimedia codecs and FFmpeg.
#   Works on Debian, Fedora and Arch.
# Usage: ./fix-codec.sh
set -e
"#;
        let info = parse_script("fix-codec.sh", "https://x", content);
        assert_eq!(info.name, "Fix Codec H.264");
        assert_eq!(info.tags, "codec, multimedia");
        assert_eq!(info.version, "2.1.0");
        assert_eq!(info.author, "Alice");
        assert!(info.use_sudo);
        assert_eq!(
            info.description,
            "Installs multimedia codecs and FFmpeg.\nWorks on Debian, Fedora and Arch."
        );
        assert_eq!(info.usage, "./fix-codec.sh");
    }

    #[test]
    fn falls_back_to_freeform_comments() {
        let content = r#"#!/usr/bin/env bash
#
# install_codecs.sh
# Fully Written By LLM
# Install common multimedia codecs and FFmpeg support for:
#   - Ubuntu / Debian / Linux Mint
#   - Fedora / RHEL
#   - Arch Linux / Manjaro
#
# Usage:
#   sudo ./install_codecs.sh
#

set -e
"#;
        let info = parse_script("fix-codecH.264.sh", "https://x", content);
        assert_eq!(info.name, "install_codecs");
        assert!(info.description.contains("install_codecs.sh"));
        assert!(info.description.contains("Ubuntu / Debian"));
        assert!(info.usage.contains("sudo ./install_codecs.sh"));
        assert!(info.use_sudo, "sudo in usage should imply use_sudo");
    }

    #[test]
    fn applies_basic_filters() {
        let mk = |name: &str, sudo: bool, tags: &str, desc: &str| ScriptInfo {
            name: name.to_string(),
            description: desc.to_string(),
            usage: format!("bash {name}"),
            tags: tags.to_string(),
            url: format!("https://x/{name}"),
            version: "1.0.0".to_string(),
            author: "A".to_string(),
            use_sudo: sudo,
            content: String::new(),
        };
        let scripts = vec![
            mk("fix-codec.sh", true, "codec, multimedia", "Install codecs and FFmpeg"),
            mk("cleanup.sh", false, "system, cleanup", "Remove junk files"),
            mk("backup.sh", true, "system, backup", "Back up home folder"),
        ];

        let all = apply_filters(&scripts, "", 0, None);
        assert_eq!(all.len(), 3);

        let sudo_only = apply_filters(&scripts, "", 1, None);
        assert_eq!(sudo_only.len(), 2);

        let no_sudo = apply_filters(&scripts, "", 2, None);
        assert_eq!(no_sudo.len(), 1);
        assert_eq!(no_sudo[0].name, "cleanup.sh");

        let by_tag = apply_filters(&scripts, "", 0, Some("codec"));
        assert_eq!(by_tag.len(), 1);
        assert_eq!(by_tag[0].name, "fix-codec.sh");

        let by_text = apply_filters(&scripts, "backup", 0, None);
        assert_eq!(by_text.len(), 1);
        assert_eq!(by_text[0].name, "backup.sh");

        let combined = apply_filters(&scripts, "system", 1, Some("backup"));
        assert_eq!(combined.len(), 1);
        assert_eq!(combined[0].name, "backup.sh");
    }

    fn temp_home(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lixvix-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        unsafe { std::env::set_var("HOME", &dir) };
        dir
    }

    #[test]
    fn bookmarks_and_recent_persist() {
        let home = temp_home("bookmarks");
        assert!(toggle_bookmark("a.sh"));
        assert!(load_bookmarks().contains(&"a.sh".to_string()));
        assert!(!toggle_bookmark("a.sh"));
        assert!(load_bookmarks().is_empty());

        mark_recent("a.sh");
        mark_recent("b.sh");
        mark_recent("a.sh");
        let recents = load_recent();
        assert_eq!(recents.len(), 2);
        assert_eq!(recents[0].0, "a.sh");
        let _ = std::fs::remove_dir_all(home);
    }
}