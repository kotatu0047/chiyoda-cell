// Windows で、実行時に黒いコンソール窓が出ないようにする
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    chiyoda_app_lib::run();
}
