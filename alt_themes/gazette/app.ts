import { Component, inject } from '@angular/core';
import { House } from '../shared/state';
import { DemoBar, Actions, Activity, Card } from '../shared/kit';
@Component({selector:'app-root',imports:[DemoBar,Actions,Activity,Card],templateUrl:'./app.html'})
export class App {s=inject(House);section='front';today=new Date().toLocaleDateString('en-US',{weekday:'long',month:'long',day:'numeric'});}
