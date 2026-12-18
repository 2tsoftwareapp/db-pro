use super::*;
use db_pro_core::domain::index_advisor::Evaluation;

fn fixture() -> AdvisorReport {
    AdvisorReport {
        fingerprint: "select id from orders where customer_id = ?".into(),
        findings: vec!["Sequential scan on orders".into()],
        recommendations: vec![Recommendation {
            ddl: r#"CREATE INDEX CONCURRENTLY "idx_orders" ON "public"."orders" ("customer_id");"#.into(),
            evaluation: Evaluation::new(Some(360.), Some(90.)),
        }],
        cleanup: vec![Cleanup {
            schema: "public".into(),
            name: "idx_old".into(),
            bytes: 2097152,
            reasons: vec!["Duplicate btree".into()],
        }],
        ..Default::default()
    }
}

#[test]
fn renders_advisor_states_in_narrow_monitor_without_submitting_sql() {
    for theme in [DbProTheme::light(), DbProTheme::dark()] {
        for (w, h) in [(1280., 800.), (1440., 900.), (1920., 1080.)] {
            for mode in ["empty", "loading", "error", "result", "review"] {
                let mut state = MonitoringState::default();
                match mode {
                    "loading" => state.advisor_started = Some(std::time::Instant::now()),
                    "error" => {
                        state.advisor = Some(Box::new(AdvisorReport {
                            error: Some("Statement unavailable".into()),
                            ..Default::default()
                        }))
                    }
                    "result" | "review" => {
                        state.advisor = Some(Box::new(fixture()));
                        state.drop_review = (mode == "review").then_some(0);
                    }
                    _ => {}
                }
                let ctx = egui::Context::default();
                DbProTheme::install_fonts(&ctx);
                theme.apply(&ctx);
                let input = egui::RawInput {
                    events:vec![egui::Event::PointerMoved(egui::pos2(60.,48.))],
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(w, h))),
                    ..Default::default()
                };
                let mut rendered=egui::Rect::NOTHING;
                let mut output = ctx.run_ui(input, |ui| {
                    ui.set_max_width(320.);
                    assert_eq!(draw(ui, theme, "postgres", &mut state), None);
                    rendered=ui.min_rect();
                });
                capture(&ctx,&output,theme,(mode,w,h));
                output.textures_delta.clear();
                assert!(rendered.width()<=321., "{mode} overflows {rendered:?}");
                assert!(!output.shapes.is_empty());
            }
        }
    }
}

fn capture(ctx:&egui::Context,output:&egui::FullOutput,theme:DbProTheme,frame:(&str,f32,f32)) {
    let (mode,width,height)=frame;
    let dark=theme.surface_panel.r()<128;
    let mut canvas=image::RgbImage::from_pixel(width as u32,height as u32,image::Rgb(theme.surface_panel.to_array()[..3].try_into().unwrap()));
    let (_,delta)=&output.textures_delta.set[0];
    let egui::ImageData::Color(atlas)=&delta.image;
    for prim in ctx.tessellate(output.shapes.clone(),output.pixels_per_point) {
        let egui::epaint::Primitive::Mesh(mesh)=prim.primitive else {continue;};
        for tri in mesh.indices.chunks_exact(3) {
            let [a,b,c]=[0,1,2].map(|n|mesh.vertices[tri[n] as usize]);
            let u=b.pos-a.pos; let v=c.pos-a.pos; let area=u.x*v.y-u.y*v.x;
            if area.abs()<0.00001 {continue;}
            let bounds=egui::Rect::from_points(&[a.pos,b.pos,c.pos]).intersect(prim.clip_rect);
            for y in bounds.top() as u32..(bounds.bottom().ceil() as u32).min(height as u32) {
                for x in bounds.left() as u32..(bounds.right().ceil() as u32).min(width as u32) {
                    let p=egui::pos2(x as f32+0.5,y as f32+0.5)-a.pos;
                    let t=(p.x*v.y-p.y*v.x)/area; let s=(u.x*p.y-u.y*p.x)/area;
                    if t<0. || s<0. || s+t>1. {continue;}
                    let uv=a.uv+(b.uv-a.uv)*t+(c.uv-a.uv)*s;
                    let texel=atlas[(((uv.x*atlas.width() as f32) as usize).min(atlas.width()-1),
                        ((uv.y*atlas.height() as f32) as usize).min(atlas.height()-1))];
                    let color=|i:usize|(a.color[i] as f32*(1.-t-s)+b.color[i] as f32*t+c.color[i] as f32*s)*texel[i] as f32/255.;
                    let pixel=canvas.get_pixel_mut(x,y);
                    for i in 0..3 {pixel[i]=(color(i)+pixel[i] as f32*(1.-color(3)/255.)) as u8;}
                }
            }
        }
    }
    canvas.save(format!("/private/tmp/640-{dark}-{width}-{mode}.png")).unwrap();
}
