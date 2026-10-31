import { Component, inject } from '@angular/core';
import { FormsModule } from '@angular/forms';
import { House } from '../shared/state';
import { DemoBar, Actions } from '../shared/kit';
@Component({selector:'app-root',imports:[FormsModule,DemoBar,Actions],templateUrl:'./app.html'})
export class App {
 s=inject(House);category='all';search='';saved=new Set<string>();onlySaved=false;
 items(){return this.s.listings().filter(l=>(!this.onlySaved||this.saved.has(l.id))&&(this.category==='all'||(this.category==='help'?l.side==='BUY':this.category==='labor'?l.economic_kind==='LABOR':l.side!=='BUY'&&l.economic_kind!=='LABOR'))&&`${l.title} ${l.description} ${l.seller_name}`.toLowerCase().includes(this.search.toLowerCase()));}
 save(id:string){this.saved.has(id)?this.saved.delete(id):this.saved.add(id);}
 symbol(title:string){const t=title.toLowerCase();return /cookie|bake|cake/.test(t)?'◒':/dog|pet/.test(t)?'♧':/plant|water|garden/.test(t)?'✿':/clean|wash|dish/.test(t)?'✧':/art|draw|paint/.test(t)?'▧':/game|movie|switch/.test(t)?'▶':'✳';}
}

