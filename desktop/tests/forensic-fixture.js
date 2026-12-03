
window.calls = [];
const phones = [{model:'SM_A207F', name:'SM A207F',target:'A',state:'device',transport:'android'}, {model:'A202SH',name:'A202SH',target:'B',state:'device',transport:'android'}];
window.__TAURI__ = {core:{invoke:async (name,args)=>{
  calls.push({name,args});
  if(name==='portable_parser_status') return {supported:true,aleapp:true,ileapp:false};
  if(name==='launch_portable_parser') return {parser:args.parser,release:'2026.5.0'};
  if(name==='terminal_menu')return ['id','uptime'];
  if(name==='device_terminal')return {output:'uid=2000(shell)'};
  if(name==='batch_devices')return {output:'test-case',devices:args.phones.map(p=>({...p,status:'completed',folder:'case/'+p.model}))};
  if(name==='tool_startup') return window.start;
  if(name==='discover_phones')return {phones};
  if(name==='list_acquisition_devices' && args.transport==='android_wireless') return [];
  if(name==='list_acquisition_devices') return phones.map(p=>({id:p.target,state:p.state,model:p.name}));
  if(name==='pick_transfer_files')return 1;
  if(name==='device_service_specs')return {};
  if(name==='phone_volumes')return ['internal','ABCD-1234'];
  if(name==='browse_phone' && args.category==='files')return args.folder ? {folders:[],entries:[]} :
    {folders:['DCIM','Empty','.hidden'],entries:[{path:'readme.txt',category:'document'}]};
  if(name==='browse_phone' && args.category==='trash')return {
    examined:30, entries:[{path:'Pictures/.trashed-123-sample.jpg',category:'photo',media_store_id:42,expires_at:2000000000}],
    media_store:{queried:true,records:1,without_readable_path:0}
  };
  if(name==='browse_phone')return {entries:[{path:'Pictures/sample.png',category:'photo'}],partial:false};
  if(name==='preview_phone_photo')return 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO64k/kAAAAASUVORK5CYII=';
  if(name==='pick_source')return {name:'training-image.dd',bytes:32};
  if(name==='repair_file')return {media_type:'png',status:'repair_available',reason:'verified',source_sha256:'d'.repeat(64)};
  if(name==='save_media')return 'fixture-repaired.png';
  if(name==='compare_sources')return {paths:{'modified.txt':{observation:'changed_contents'}}};
  if(name==='capture_status')return {};
  if(name==='forensic_tool_status')return [['fls',false],['adb',true],['bulk_extractor',true],['foremost',true],['scalpel',false]];
  if(name==='analyze_image')return {files:2,output:'image-report',preview:args.tool==='autopsy_copy'?'data/capture.dd':args.tool};
  if(name==='read_screen_frame')return 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO64k/kAAAAASUVORK5CYII=';
  if(name==='inspect_export_records')return {records:[{id:1,url:'example.invalid',visit_count:2}],time_encoding:'unix_microseconds',source_sha256:'b'.repeat(64)};
  if(name==='search_evidence')return {source:'training-image.dd', query:args.query,encoding:'UTF-8',bytes_examined:32,matches:2,offsets:[2,14],source_sha256:'a'.repeat(64)};
  if(name==='capture_usb_device' && args.forensic)return {output:'/fixture/phone-clone',files:2,bytes:64,elapsed_ms:3000,bytes_per_second:21,inventory_sha256:'f'.repeat(64),scope:'shared storage',clone_coverage:{status:'partial',transport:'adb_usb',excluded:['Private app storage'],issues:['Live source changed.'],source_hashes:{matched:1,mismatched:1,source_only:0,saved_only:0,unreadable:0}}};
  if(name==='capture_usb_device')return {output:'training-capture',files:1,bytes:32};
  if(name==='select_recent_capture')return {slot:'ios_export',selection:{name:'training-capture',bytes:null}};
  if(name==='list_fat_candidates')return {source_sha256:'a'.repeat(64),interpretation:'Assumed contiguous',candidates:[{observed_short_name:'_EST.TXT',length:4,directory_entry_offset:42}]};
  if(name==='recover_fat_candidate')return {output:'selected-copy.bin',sha256:'a'.repeat(64)};
  if(name==='filesystem_timeline')return {files:2,output:'training-report',preview:'0|/SEED.TXT|123'};
  return null;
}}};
