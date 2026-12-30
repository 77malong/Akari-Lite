//! Run the actual Slint windows with synthetic data and no network.
use crate::{Data, NativeApp, Selection, desktop, state::Shared};
use slint::{ComponentHandle, Model, Timer, TimerMode, Window};
use std::{
    cell::Cell,
    path::{Path, PathBuf},
    rc::Rc,
    time::{Duration, Instant},
};
pub struct Check {
    pub passed: Rc<Cell<bool>>,
    _timer: Timer,
}
pub fn conceal(w: &Window) {
    w.set_position(slint::PhysicalPosition::new(-12500, -12000))
}
fn capture(w: &Window, folder: &Path, name: &str) -> Result<(), Box<dyn std::error::Error>> {
    if std::env::var_os("AKARI_TEST_SCREENSHOTS").is_none() {
        return Ok(());
    }
    let pixels = w.take_snapshot()?;
    image::save_buffer(
        folder.join(format!("{name}.png")),
        pixels.as_bytes(),
        pixels.width(),
        pixels.height(),
        image::ColorType::Rgba8,
    )?;
    Ok(())
}
// Inject events directly into our off-screen Slint surface. Never send Windows input.
fn logical_width(win: &Window) -> f32 {
    win.size().width as f32 / win.scale_factor()
}
// Both the solo card and the middle card of five cover the window center.
// Find the first band of exposed canvas below them in the rendered frame.
// Sample the canvas itself, so there is no dependency on theme colors.
fn first_row_bottom(win: &Window, second_team: bool) -> Result<f32, Box<dyn std::error::Error>> {
    let pixels = win.take_snapshot()?;
    let (w, h) = (pixels.width() as usize, pixels.height() as usize);
    let bytes = pixels.as_bytes();
    let pixel = |x: usize, y: usize| &bytes[4 * (y * w + x)..][..4];
    let canvas = pixel(w / 2, h - 5);
    let clear = |y| (w / 2 - 32..w / 2 + 32).all(|x| pixel(x, y) == canvas);
    if clear(h / 3) || clear(3 * h / 4) == second_team {
        return Err(format!("wrong number of rendered rows, expected second={second_team}").into());
    }
    let bottom = (h / 3..h * 3 / 5)
        .find(|&y| clear(y) && clear(y + 1))
        .ok_or("missing half-height gap")?;
    Ok(bottom as f32 / win.scale_factor())
}
fn tap(win: &Window, x: f32, y: f32) {
    use slint::platform::{PointerEventButton, WindowEvent};
    let position = slint::LogicalPosition::new(x, y);
    let button = PointerEventButton::Left;
    win.dispatch_event(WindowEvent::PointerMoved { position });
    win.dispatch_event(WindowEvent::PointerPressed { position, button });
    win.dispatch_event(WindowEvent::PointerReleased { position, button });
    win.dispatch_event(WindowEvent::PointerExited);
}
fn gesture(win: &Window, from: (f32, f32), to: (f32, f32), right: bool) {
    use slint::platform::{PointerEventButton, WindowEvent};
    let button = if right {
        PointerEventButton::Right
    } else {
        PointerEventButton::Left
    };
    let pos = |pair: (f32, f32)| slint::LogicalPosition::new(pair.0, pair.1);
    win.dispatch_event(WindowEvent::PointerMoved {
        position: pos(from),
    });
    win.dispatch_event(WindowEvent::PointerPressed {
        position: pos(from),
        button,
    });
    if from != to {
        win.dispatch_event(WindowEvent::PointerMoved { position: pos(to) })
    }
    win.dispatch_event(WindowEvent::PointerReleased {
        position: pos(to),
        button,
    });
    win.dispatch_event(WindowEvent::PointerExited);
}
fn scroll_test(win: &Window, log: &mut String) -> Result<(), Box<dyn std::error::Error>> {
    use slint::platform::WindowEvent;
    let at = slint::LogicalPosition::new(700., 350.);
    win.dispatch_event(WindowEvent::PointerMoved { position: at });
    let mut samples = Vec::new();
    for _ in 0..21 {
        let begin = Instant::now();
        win.dispatch_event(WindowEvent::PointerScrolled {
            position: at,
            delta_x: 0.,
            delta_y: -77.,
        });
        let frame = win.take_snapshot()?;
        samples.push(begin.elapsed().as_micros());
        std::hint::black_box(&frame);
    }
    win.dispatch_event(WindowEvent::PointerExited);
    samples.sort_unstable();
    log.push_str(&format!(
        "scroll_snapshot_21_median_us={} p95_us={}\n",
        samples[10], samples[19]
    ));
    Ok(())
}
pub fn exercise(
    main: &NativeApp,
    sel: &Selection,
    state: Shared,
    tray: Option<Rc<desktop::Tray>>,
    begin: Instant,
) -> std::io::Result<Check> {
    let dir = PathBuf::from(
        std::env::var_os("AKARI_NATIVE_TEST_OUT").ok_or(std::io::ErrorKind::InvalidInput)?,
    );
    std::fs::create_dir_all(&dir)?;
    let w = main.clone_strong();
    let a = sel.clone_strong();
    let passed = Rc::new(Cell::new(false));
    let done = passed.clone();
    let mut log = format!("created_ms={}\n", begin.elapsed().as_millis());
    let mut roster = Vec::new();
    let mut two_team_bottom = 0.;
    let mut step = 0;
    let mut ready = Instant::now();
    let t = Timer::default();
    t.start(TimerMode::Repeated,Duration::from_millis(290),move||{
  // Snapshot encoding can take longer than the periodic timer. Give Slint
  // a full event-loop turn after the last input, including the hover timer.
  if Instant::now()<ready{return}
  let mut run=||->Result<bool,Box<dyn std::error::Error>>{
   let d=w.global::<Data>();let click=|n:&str,i,v:&str|d.invoke_act(n.into(),i,v.into());
   match step{
    0=>{capture(w.window(),&dir,"main")?;let mut s=state.lock().unwrap();crate::demo::populate(&mut s);
     roster=s.people.clone();s.revision+=1;step=199;}
    200=>{
     two_team_bottom=first_row_bottom(w.window(),true)?;
     let mut s=state.lock().unwrap();
     s.snap=serde_json::json!({"phase":"Lobby","mode":"KIWI","queueId":2400});
     s.people.truncate(1);s.people[0].lane.clear();s.people[0].spells=[4,32];s.revision+=1;
    }
    201|203|204=>{
     let (count,allies)=match step{201=>(1,1),203=>(5,5),_=>(1,0)};
     if d.get_players().row_count()!=count||d.get_allies()!=allies{return Err("single-team roster".into())}
     let bottom=first_row_bottom(w.window(),false)?;
     log.push_str(&format!("team_layout players={count} allies={allies} bottom={bottom:.1} paired={two_team_bottom:.1}\n"));
     if (bottom-two_team_bottom).abs()>1.5{return Err("single team changed card height".into())}
     if step==201{
      capture(w.window(),&dir,"live-solo")?;
      use slint::platform::WindowEvent;
      let position=slint::LogicalPosition::new(logical_width(w.window())/2.,bottom-26.);
      w.window().dispatch_event(WindowEvent::PointerMoved{position});
      w.window().dispatch_event(WindowEvent::PointerScrolled{position,delta_x:0.,delta_y:-350.});
      w.window().dispatch_event(WindowEvent::PointerExited);
     }else if step==203{
      let mut s=state.lock().unwrap();s.people=vec![roster[5].clone()];s.revision+=1;
     }else{
      let mut s=state.lock().unwrap();s.people=std::mem::take(&mut roster);
      s.snap=serde_json::json!({"mode":"CLASSIC","queueId":420,"gameId":777,"phase":"InProgress",
        "teamOne":[{"puuid":"sample0"}],"teamTwo":[{"puuid":"sample5"}]});
      crate::game_clock::inject(&mut s,164);s.revision+=1;step=0;
     }
    }
    202=>{
     if d.get_live_scroll()>= -1.{return Err("single-team history did not scroll".into())}
     log.push_str(&format!("solo_scroll={}\n",d.get_live_scroll()));
     let mut s=state.lock().unwrap();s.people=roster[..5].to_vec();s.revision+=1;
    }
    1=>{if d.get_players().row_count()!=10{return Err("roster".into())}capture(w.window(),&dir,"live")?;
     if d.get_cards().row_count()!=10 || d.get_cards().iter().any(|c|c.games.row_count()!=50||c.heroes.row_count()==0||c.level.is_empty()||c.flex_tier==0){return Err("live history".into())}
     if d.get_clock_slot()!=0{return Err("early clock".into())}
     if d.get_live_context()||!d.get_red_band().key.is_empty(){return Err("context must default off".into())}
     click("desk-option",0,"live-context");
     step=139;
    }
    140=>{
     if !d.get_live_context(){return Err("context option".into())}
     {
      let mut s=state.lock().unwrap();
      crate::game_clock::inject(&mut s,165);
      crate::game_clock::inject_context(&mut s,200,crate::context::Signals{
       kills:Some(0),deaths:Some(1),assists:Some(0),dead:Some(true),respawn:Some(8),
       level:Some(3),cs:Some(12),items:Some(2),death:Some(163),fight:Some(163),last_team:Some(100),
       ..Default::default()
      });
     }
     w.window().dispatch_event(slint::platform::WindowEvent::PointerMoved{position:slint::LogicalPosition::new(466.,566.)});step=84;
    }
    85=>{
     if !d.get_hover_open()||d.get_popup_kind()!=50{
      let c=d.get_cards().row_data(6).ok_or("missing enemy jungler")?;
      return Err(format!("jungle hover: open={} pending={} kind={} selected={} map={} text={} tabs={}",d.get_hover_open(),d.get_hovering(),d.get_popup_kind(),d.get_popup_owner(),c.info.jg,c.scout_tip.len(),c.scout_tabs.row_count()).into())
     }
     let detail=d.get_cards().row_data(d.get_popup_owner() as usize).ok_or("hover owner")?;
     if d.get_clock_slot()!=1 || detail.bands.row_count()!=12{return Err("clock rollover on player card".into())}
     if d.get_red_band().key!="sample5" || !d.get_red_band().mid.contains("复活 8 秒") || !d.get_blue_band().key.is_empty(){return Err("context card identity".into())}
     if !detail.scout_tip.contains("首参杀") || detail.scout_tabs.row_count()<2 {return Err("jungle content".into())}
     capture(w.window(),&dir,"jungle-hover")?;
     w.window().dispatch_event(slint::platform::WindowEvent::PointerExited);
     click("tag-preset",0,"");step=59;
    }
    60=>{
     capture(w.window(),&dir,"live-default")?;
     click("tag-preset",1,"");
    }
    61=>{
     let position=slint::LogicalPosition::new(181.,322.);
     use slint::platform::WindowEvent;
     w.window().dispatch_event(WindowEvent::PointerMoved{position});
     w.window().dispatch_event(WindowEvent::PointerScrolled{position,delta_x:0.,delta_y:-540.});
     w.window().dispatch_event(WindowEvent::PointerExited);
     step=29;
    }
    30=>{
     capture(w.window(),&dir,"live-scrolled")?;
     if d.get_live_scroll()>= -1.||d.get_other_scroll().abs()>1.{return Err("independent scrolling".into())}
     log.push_str(&format!("live_scroll={} next={} histories=10x50\n",d.get_live_scroll(),d.get_other_scroll()));
     step=39;
     w.window().dispatch_event(slint::platform::WindowEvent::PointerMoved{position:slint::LogicalPosition::new(180.,168.)});
    }
    40=>{
     capture(w.window(),&dir,"tag-flash")?;
     if !d.get_hover_open() || d.get_popup_kind()!=9{return Err("flash hover".into())}
     log.push_str(&format!("popup={} open={} x={} y={}\n",d.get_popup_kind(),d.get_hover_open(),d.get_popup_x(),d.get_popup_y()));
     w.window().dispatch_event(slint::platform::WindowEvent::PointerMoved{position:slint::LogicalPosition::new(217.,226.)});
    }
    41=>{
     capture(w.window(),&dir,"tag-score")?;
     if !d.get_hover_open() || d.get_popup_kind()!=20{return Err("score hover".into())}
     w.window().dispatch_event(slint::platform::WindowEvent::PointerMoved{position:slint::LogicalPosition::new(130.,168.)});
    }
    42=>{
     capture(w.window(),&dir,"tag-met")?;
     if !d.get_hover_open()||d.get_popup_kind()!=4{return Err("met hover".into())}
     w.window().dispatch_event(slint::platform::WindowEvent::PointerMoved{position:slint::LogicalPosition::new(58.,122.)});
     step=49;
    }
    50=>{
     if !d.get_hover_open(){return Err("keep met popup".into())}
     tap(w.window(),58.,122.);
    }
    51=>{
     if d.get_detail().is_empty()||d.get_members().row_count()!=10{return Err("met click to match".into())}
     capture(w.window(),&dir,"detail")?;
     tap(w.window(),1047.,111.);
    }
    52=>{
     if !d.get_detail().is_empty(){return Err("wide close button".into())}
     tap(w.window(),623.,551.);
    }
    53=>{
     if d.get_editing_key()!="sample7"||d.get_editing()<0{return Err("edit mark".into())}
     capture(w.window(),&dir,"tag-note")?;
     d.set_mark_text("测试玩家标记".into());
     tap(w.window(),816.,497.);
    }
    54=>{
     if d.get_editing()>=0 || d.get_cards().row_data(7).unwrap().note!="测试玩家标记"{return Err("save mark".into())}
     tap(w.window(),623.,551.);
    }
    55=>{tap(w.window(),551.,497.);}
    56=>{
     if d.get_editing()>=0 || !d.get_cards().row_data(7).unwrap().note.is_empty(){return Err("remove mark".into())}
     step=42;tap(w.window(),389.,17.);
    }
    43=>{
     capture(w.window(),&dir,"tag-settings")?;
     if !d.get_show_tags(){return Err("tag settings".into())}
     tap(w.window(),447.,623.);
    }
    44=>{
     log.push_str(&format!("options_on={}\n",d.get_tag_options().iter().filter(|r|r.on).count()));
     if d.get_tag_options().iter().filter(|r|r.on).count()!=13{return Err("V6 default switches".into())}
     tap(w.window(),928.,622.);
     step=56;
    }
    57=>{
     tap(w.window(),389.,17.);
    }
    58=>{
     tap(w.window(),530.,623.);
     tap(w.window(),928.,622.);
     step=44;
    }
    45=>{
     if d.get_show_tags()||d.get_tag_options().iter().filter(|r|r.on).count()!=21{return Err("show all tags".into())}
     step=99;tap(w.window(),306.,17.);
    }
    100=>{if d.get_pane()!=4{return Err("sort panel".into())}capture(w.window(),&dir,"sorting")?;tap(w.window(),502.,287.);step=30;}
    31=>{
     if d.get_sort_order()!=1 || d.get_cards().row_data(0).ok_or("empty sort")?.info.key!="sample2"{return Err("win sort".into())}
     let lines=d.get_cards().row_data(0).unwrap().lines;
     tap(w.window(),123.,172.+19.*lines.min(10)as f32);
    }
    32=>{
     let count=d.get_history().row_count();
     if d.get_page()!=1 || d.get_hero_name().is_empty() || count==0 || count>=50 || state.lock().unwrap().focus!="sample2"{return Err("sorted champion link".into())}
     capture(w.window(),&dir,"hero-filter")?;
     log.push_str(&format!("filtered_history={count} sorted_player=sample2\n"));
     click("clear-hero",0,"");
    }
    33=>{
     if d.get_history().row_count()!=50{return Err("clear champion filter".into())}
     click("page",0,"");
    }
    34=>tap(w.window(),323.,99.),
    35=>{
        capture(w.window(),&dir,"tag-menu")?;
        log.push_str(&format!("menu={} xy={}/{}\n",d.get_menu_index(),d.get_menu_x(),d.get_menu_y()));
        tap(w.window(),280.,280.);
    }
    36=>{
     log.push_str(&format!("page={} selected={:?}\n",d.get_page(),state.lock().unwrap().selected));
     if d.get_page()!=2||!state.lock().unwrap().selected.contains("sample2"){return Err("card preview".into())}
     click("sort-live",0,"");click("page",0,"");
     w.window().set_size(slint::LogicalSize::new(1248.,650.));
    }
    37=>{
     capture(w.window(),&dir,"live-short")?;
     w.window().set_size(slint::LogicalSize::new(1372.,818.));
    }
    38=>{
     tap(w.window(),440.,100.);click("select",1,"");step=299;
    }
    // Let the secondary window handle its first DPI/resize event before
    // measuring it. Keep the same 409px expectation at every scale.
    300=>{step=1;}
    2=>{
     if d.get_history().row_count()!=50||!a.window().is_visible(){return Err("profile/selection".into())}
     if !desktop::check_popup(a.window()){return Err("selection topmost".into())}
     capture(w.window(),&dir,"profile")?;capture(a.window(),&dir,"selection")?;
     if a.global::<Data>().get_picks().row_count()!=8{return Err("bench".into())}
     let bench=logical_width(a.window());
     log.push_str(&format!("scale={} selection_width={bench:.1}\n",w.window().scale_factor()));
     if (bench-409.).abs()>2.{return Err("logical popup size".into())}
     tap(a.window(),bench*0.5-24.,249.);
     if d.get_matches().row_count()!=10 || d.get_tabs().row_count()<2{return Err("profile paging".into())}
     gesture(w.window(),(190.,53.),(190.,53.),true);step=119;
    }
    120=>{if d.get_tab_menu()<0{return Err("player context".into())}capture(w.window(),&dir,"player-menu")?;tap(w.window(),522.,159.);gesture(w.window(),(190.,55.),(364.,55.),false);}
    121=>{if d.get_tabs().row_data(1).ok_or("second tab")?.key!="sample2"{return Err("drag tab".into())}click("desk-tab",0,"sample2");d.invoke_open(5);}
    122=>{capture(w.window(),&dir,"mastery")?;d.set_pane(0);tap(w.window(),1223.,306.); step=69;}
    70=>{
     if d.get_expanded_id().is_empty()||d.get_members().row_count()!=10{return Err("inline details".into())}
     capture(w.window(),&dir,"profile-expanded")?;
     tap(w.window(),719.,391.);
    }
    71..=74=>{
     let tab=step-70;
     if d.get_review_tab()!=[0,1,5,2,4][tab as usize]||tab>=3&&d.get_events().row_count()==0{return Err(format!("match tab {tab}").into())}
     capture(w.window(),&dir,["","profile-table","profile-runes","profile-events","profile-time"][tab as usize])?;
     if tab==4{click("q-section",4,""); w.window().dispatch_event(slint::platform::WindowEvent::PointerScrolled{position:slint::LogicalPosition::new(811.,556.),delta_x:0.,delta_y:-229.}); step=100;}else{let next=[1,5,2,4][tab as usize];let index=d.get_review_options().iter().position(|v|v.id==next).ok_or("next tab")?;tap(w.window(),505.+(index as f32+0.5)*724./(d.get_review_options().row_count() as f32),391.);}
    }
    101=>{capture(w.window(),&dir,"timeline-full")?;if d.get_curve().row_count()<10{return Err("timeline curve".into())}d.set_chart_individual(true);click("redraw",0,"");}
    102=>{if d.get_curve().row_count()<10{return Err("individual".into())}capture(w.window(),&dir,"timeline-player")?;click("q-section",3,"");}
    103=>{if d.get_events().row_count()<3{return Err("builds".into())}capture(w.window(),&dir,"profile-builds")?;click("q-section",1,"");d.set_stat_filter("伤害".into());}
    104=>{capture(w.window(),&dir,"stats-filter")?;if d.get_grid().row_count()<3{return Err("grid".into())}
     w.window().dispatch_event(slint::platform::WindowEvent::PointerMoved{position:slint::LogicalPosition::new(560.,282.)});step=127;
    }
    128=>{capture(w.window(),&dir,"stats-hover")?;w.window().dispatch_event(slint::platform::WindowEvent::PointerExited);click("q-section",2,"");step=104;}
    105=>{capture(w.window(),&dir,"events-full")?;tap(w.window(),1164.,206.);}
    106=>{capture(w.window(),&dir,"event-map")?;if d.get_event_idx()<0{return Err("event map".into())}d.set_event_idx(-1);click("q-expand",0,&d.get_expanded_id().to_string());click("q-page",0,"");w.window().dispatch_event(slint::platform::WindowEvent::PointerScrolled{position:slint::LogicalPosition::new(811.,557.),delta_x:0.,delta_y:810.});step=74;}
    75=>{tap(w.window(),382.,316.);}
    76=>{
     if d.get_current_page()!=2{return Err("next page".into())}
     tap(w.window(),437.,317.);
    }
    77=>{
     if !d.get_open_options(){return Err("history filters".into())}
     capture(w.window(),&dir,"profile-filters")?;
     crate::game_clock::inject(&mut state.lock().unwrap(),164);
     tap(w.window(),157.,121.);
     tap(w.window(),430.,378.);
    }
    78=>{
     if d.get_view_mode()!=1||d.get_tips().row_count()<3{return Err("scout entry".into())}
     let outlook=d.get_outlook();
     if outlook.row_count()!=12 || d.get_clock_slot()!=0 || !d.get_following()
       || !outlook.row_data(0).is_some_and(|r|r.mark=="2:00–3:00" && r.sub.contains("首参杀"))
       || !outlook.row_data(11).is_some_and(|r|r.mark=="13:00–14:00")
       || !d.get_tips().row_data(0).is_some_and(|r|r.sub.contains("24 野刀") && r.sub.contains("首参杀")){
         return Err("missing pace or timeline scenarios".into())
     }
     capture(w.window(),&dir,"jungle")?;
     {
      let mut s=state.lock().unwrap();
      crate::game_clock::inject(&mut s,165);
      crate::game_clock::inject_context(&mut s,100,crate::context::Signals{
       level:Some(3),cs:Some(16),kills:Some(0),deaths:Some(0),assists:Some(1),items:Some(2),
       ka:Some(152),fight:Some(152),last_team:Some(100),cs_change:Some(160),
       ..Default::default()
      });
     }
     tap(w.window(),1046.,466.);
     tap(w.window(),765.,310.);
    }
    79=>{
     if !d.get_following() || d.get_clock_slot()!=1{return Err("clock not following at 2:45".into())}
     if !d.get_adjusted() || !d.get_active_band().mid.contains("16 补刀") || !d.get_active_band().end.contains("协同"){return Err("public scoreboard context".into())}
     if d.get_period()!=1||d.get_map_side()!=1{return Err(format!("scout filters {} / {}",d.get_period(),d.get_map_side()).into())}
     capture(w.window(),&dir,"jungle-split")?;
     w.window().dispatch_event(slint::platform::WindowEvent::PointerScrolled{position:slint::LogicalPosition::new(866.,436.),delta_x:0.,delta_y:-580.});
     step=86;
    }
    87=>{
     capture(w.window(),&dir,"jungle-prompts")?;
     crate::game_clock::inject(&mut state.lock().unwrap(),285);step=134;
    }
    135=>{
     if d.get_adjusted() || !d.get_profile_band().key.is_empty(){return Err("stale context did not clear".into())}
     if !d.get_following() || d.get_clock_slot()!=3 || !d.get_outlook().row_data(3).is_some_and(|r|r.sub.contains("新交战")){return Err("new fights at 4:45".into())}
     capture(w.window(),&dir,"jungle-new-wave")?;
     crate::game_clock::inject(&mut state.lock().unwrap(),840);
    }
    136=>{
     if d.get_clock_slot()!=12||d.get_following(){return Err("clock after 14:00".into())}
     log.push_str("clock_rollover=1 history_after_end=1 new_wave=1 context_off=1 context_card=1 context_profile=1 context_fallback=1\n");
     step=79;
     click("q-panel",0,"");click("q-page",0,"");
     w.window().set_size(slint::LogicalSize::new(890.,610.));
    }
    80=>{
     capture(w.window(),&dir,"profile-small")?;
     w.window().set_size(slint::LogicalSize::new(1372.,818.));
    }
    81=>{tap(w.window(),1055.,263.);}
    82=>{
     if d.get_profile_key()!="sample1"{return Err("roster navigation".into())}
     capture(w.window(),&dir,"profile-other")?;
     tap(w.window(),366.,55.);
    }
    83=>{
     if d.get_profile_key()!="sample0"{return Err("tab restore".into())}
     log.push_str("profile=10x5 inline_tabs=6 roster_jump=1 history_menu=1 tab_restore=1 scout=1 map_split=1 narrow=1\n");
     if d.get_mastery().row_count()<1||d.get_neighbors().row_count()<1{return Err("mastery or recent players".into())}
     w.window().dispatch_event(slint::platform::WindowEvent::PointerScrolled{position:slint::LogicalPosition::new(335.,465.),delta_x:0.,delta_y:-1450.});step=87;
    }
    88=>{
     capture(w.window(),&dir,"profile-recent")?;
     if d.get_list_position().abs()>1.{return Err("sidebar should scroll independently".into())}
     scroll_test(w.window(),&mut log)?;
     step=19;
    }
    20=>{
     if d.get_list_position() >= -1.{return Err("profile wheel did not scroll".into())}
     log.push_str(&format!("scrolled_px={}\n",-d.get_list_position()));
     capture(w.window(),&dir,"scrolled")?;step=2;
     click("page",2,"");tap(a.window(),logical_width(a.window())-22.,13.);
    }
    3=>{
     if state.lock().unwrap().board.held!=104{return Err("demo bench swap".into())}
     if a.window().is_visible(){return Err("hide selection".into())}
     capture(w.window(),&dir,"messages")?;tap(w.window(),642.,152.);step=122;}
    123=>{if d.get_preset()!=3{return Err("fixed text tab".into())}click("desk-template",0,"new");click("desk-template",0,"name:资源提醒");click("text",0,"小龙前先回城补给\n河道一起做视野");click("desk-bind",2,"");}
    124=>{if d.get_snippets().row_count()!=2||d.get_shortcut()!=2||!d.get_preview().contains("河道"){return Err("snippet edit".into())}capture(w.window(),&dir,"fixed-text")?;click("page",3,"");step=3;click("select",1,"");
    }
    4=>{
     if !a.window().is_visible(){return Err("reopen".into())}
     capture(w.window(),&dir,"rewards")?;capture(a.window(),&dir,"swapped")?;
     if a.global::<Data>().get_held()!=104{return Err("swapped selection".into())}click("select",0,"");tap(w.window(),355.,232.);step=124;}
    125=>{if d.get_reward_panels().row_data(0).ok_or("grant section")?.list.row_count()!=4{return Err("grant toggle".into())}tap(w.window(),372.,272.);}
    126=>{capture(w.window(),&dir,"reward-choice")?;if state.lock().unwrap().gifts[0].selected.len()!=1{return Err("reward choice".into())}tap(w.window(),176.,52.);step=129;}
    130=>{if !d.get_tool_messages()||d.get_page()!=2{return Err("toolbox send tab".into())}tap(w.window(),100.,52.);}
    131=>{if d.get_page()!=3{return Err("toolbox return".into())}click("page",4,"");step=4;
     w.window().set_size(slint::LogicalSize::new(890.,610.));
    }
    5=>{capture(w.window(),&dir,"settings")?;click("page",0,"");}
    6=>{capture(w.window(),&dir,"compact")?;tap(w.window(),130.,339.);}
    7=>{
     if d.get_detail().is_empty()||d.get_members().row_count()!=10{return Err("live match tap".into())}
     capture(w.window(),&dir,"detail-small")?;
     w.window().dispatch_event(slint::platform::WindowEvent::PointerScrolled{position:slint::LogicalPosition::new(476.,413.),delta_x:0.,delta_y:-330.});step=89;
    }
    90=>{
     if d.get_review_scroll()>= -1.{return Err("live review did not scroll".into())}
     capture(w.window(),&dir,"detail-bottom")?;
     tap(w.window(),805.,75.);
    }
    91=>{
     if !d.get_detail().is_empty(){return Err("small close button".into())}
     tap(w.window(),130.,339.);
    }
    92=>{
     if d.get_detail().is_empty(){return Err("reopen live review".into())}
     tap(w.window(),318.,128.);
    }
    93=>{
     if d.get_review_tab()!=1{return Err("live table click".into())}
     let text:slint::SharedString=slint::platform::Key::Escape.into();
     w.window().dispatch_event(slint::platform::WindowEvent::KeyPressed{text:text.clone()});
     w.window().dispatch_event(slint::platform::WindowEvent::KeyReleased{text});
    }
    94=>{
     if !d.get_detail().is_empty(){return Err("Escape close".into())}
     tap(w.window(),130.,339.);
    }
    95=>{
     if d.get_detail().is_empty(){return Err("second reopen".into())}
     tap(w.window(),69.,320.);
    }
    96=>{if !d.get_detail().is_empty(){return Err("outside close".into())}tap(w.window(),26.,154.);step=7;}
    8=>{if d.get_page()!=4{return Err("navigation".into())}
       if d.get_prefs().row_count()!=7 || !d.get_prefs().iter().any(|r|r.key=="hotkeys"){return Err("settings after feature removal".into())}tap(w.window(),187.,53.);}
    9=>{if d.get_config_tab()!=1{return Err("settings tab".into())}capture(w.window(),&dir,"settings-select")?;tap(w.window(),801.,286.);step=109;}
    110=>{if d.get_pane()!=3||d.get_pool().row_count()<5{return Err("edit picks".into())}click("star",53,"");click("star",112,"");click("star",22,"");}
    111=>{capture(w.window(),&dir,"wishlist")?;gesture(w.window(),(480.,262.),(480.,173.),false);}
    112=>{if d.get_queue().row_data(0).ok_or("queue")?.id!=22{return Err("wish reorder".into())}d.set_pane(0);tap(w.window(),25.,589.);}
    113=>{if d.get_pane()!=1{return Err("settings button".into())}capture(w.window(),&dir,"preferences")?;d.set_setting(2);}
    114=>{capture(w.window(),&dir,"preferences-live")?;d.set_pane(0);step=131;}
    132=>{tap(w.window(),565.,17.);step=114;}
    115=>{if d.get_pane()!=2||d.get_directory().row_count()<2{return Err("player search".into())}click("desk-pin",0,"sample0");}
    116=>{capture(w.window(),&dir,"search")?;if d.get_pinned().row_count()!=1{return Err("search pin".into())}tap(w.window(),166.,177.);step=128;}
    129=>{if d.get_directory().row_count()!=5{return Err("friend directory".into())}capture(w.window(),&dir,"friends")?;d.set_pane(0);click("select",1,"");step=116;}
    117=>{capture(a.window(),&dir,"guide-before")?;tap(a.window(),54.,279.);}
    118=>{let ad=a.global::<Data>();if ad.get_guide_blocks().row_count()<3{return Err("guide open".into())}capture(a.window(),&dir,"guide")?;if ad.get_held()!=104{return Err("guide changed hero".into())}click("select",0,"");click("q-home",0,"");click("page",1,"");step=126;}
    127=>{capture(w.window(),&dir,"home-account")?;click("page",5,"");step=9;}
    10=>{capture(w.window(),&dir,"about")?;tap(w.window(),logical_width(w.window())-22.,17.);}
    11=>{if w.window().is_visible(){return Err("close to tray".into())}
         tray.as_ref().ok_or("tray initialization")?.exercise_click();}
    12=>{if !w.window().is_visible()||state.lock().unwrap().request_main==0{return Err("restore from tray".into())}
       log.push_str("PASS settings=1 wishlist_drag=1 player_drag=1 tab_menu=1 contacts=1 guide=1 chart=2 stats=1 skills=1 kill_map=1 templates=1 reward_group=1 tray_restore=1 topmost=1 roster=10 games=50 popups=1 bench=8 swapped=104 hide_reopen=1 detail_close=3 detail_scroll=1 compact=1 tag_hover=3 met_click=1 notes=1 tag_preset=1 live_sort=1 independent_scroll=1 champion_filter=1 card_preview=1 short=1\n");return Ok(true)}
    _=>unreachable!()
   }
   Ok(false)
  };
  match run(){Ok(false)=>{ready=Instant::now()+Duration::from_millis(170);step+=1;return},Ok(true)=>done.set(true),Err(e)=>log.push_str(&format!("failure step={step}: {e}\n"))}
  let _=std::fs::write(dir.join("status.txt"),&log);
  let _=slint::quit_event_loop();
 });
    Ok(Check { passed, _timer: t })
}
